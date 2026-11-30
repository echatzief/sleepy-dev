use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use super::artifacts::{self, PrArtifact, Problems, ReportedCommand};
use super::{Cancelled, EventSink, Orchestrator, Step, rules};
use crate::config::repo::{self as repo_config, RepoConfig};
use crate::db::{Database, NewFinding, NewValidation, RunPatch};
use crate::git;
use crate::pi::Settled;
use crate::prompts::{self, PromptSources, tasks};
use crate::runtime::{
    AgentContainerSpec, CONTAINER_GIT_COMMON, CONTAINER_WORKSPACE, ImageSpec, Mount, Runtime, image,
};
use crate::state::run_dir;
use crate::types::*;

const VALIDATION_TIMEOUT: Duration = Duration::from_secs(30 * 60);
const VALIDATION_OUTPUT_KEEP: usize = 16 * 1024;

pub(crate) type Partials = Arc<Mutex<HashMap<Id, StagePartial>>>;

/// Events are queued in order to a writer task that assigns `seq`, persists non-delta events and
/// updates the `StagePartial` before sending, so a UI that subscribes before reading
/// `get_stage_partial`/`get_stage_events` can merge by `seq` without gaps or duplicates.
pub(crate) struct StageCtx {
    pub run_id: RunId,
    pub stage_id: Id,
    tx: mpsc::UnboundedSender<(String, StageEventBody)>,
    writer: tokio::task::JoinHandle<()>,
    usage: Mutex<Option<Usage>>,
}

impl StageCtx {
    pub fn new(
        run_id: &str,
        stage_id: Id,
        sink: Arc<dyn EventSink>,
        db: Database,
        partials: Partials,
    ) -> Self {
        lock(&partials).insert(
            stage_id,
            StagePartial {
                seq: db.last_event_seq(),
                ..Default::default()
            },
        );
        let (tx, mut rx) = mpsc::unbounded_channel::<(String, StageEventBody)>();
        let run = run_id.to_owned();
        let writer = tokio::spawn(async move {
            while let Some((ts, body)) = rx.recv().await {
                let ev = StageEvent {
                    seq: db.next_event_seq(),
                    run_id: run.clone(),
                    stage_id,
                    ts,
                    body,
                };
                if !ev.body.is_live_only()
                    && let Err(e) = db.insert_event(&ev).await
                {
                    tracing::warn!("persisting stage event: {e:#}");
                }
                if let Some(p) = lock(&partials).get_mut(&stage_id) {
                    p.seq = ev.seq;
                    match &ev.body {
                        StageEventBody::TextDelta { delta } => p.text.push_str(delta),
                        StageEventBody::ThinkingDelta { delta } => p.thinking.push_str(delta),
                        StageEventBody::AssistantText { .. } | StageEventBody::ToolStart { .. } => {
                            p.text.clear();
                            p.thinking.clear();
                        }
                        StageEventBody::Log { level, .. } if level == "error" => {
                            p.text.clear();
                            p.thinking.clear();
                        }
                        _ => {}
                    }
                }
                sink.stage_event(&ev);
            }
            lock(&partials).remove(&stage_id);
        });
        Self {
            run_id: run_id.to_owned(),
            stage_id,
            tx,
            writer,
            usage: Mutex::new(None),
        }
    }

    pub fn emit(&self, body: StageEventBody) {
        if let StageEventBody::Usage { usage } = &body {
            *self.usage.lock().unwrap_or_else(|e| e.into_inner()) = Some(usage.clone());
        }
        let _ = self.tx.send((crate::db::now(), body));
    }

    pub fn log(&self, level: &str, message: impl Into<String>) {
        self.emit(StageEventBody::Log {
            level: level.into(),
            message: message.into(),
        });
    }

    pub fn usage(&self) -> Option<Usage> {
        self.usage.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub async fn finish(self) {
        drop(self.tx);
        let _ = self.writer.await;
    }
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

enum Collected {
    Plan {
        plan: String,
        change_type: ChangeType,
    },
    Implementation {
        summary: String,
        commit_subject: String,
        reported: Option<Vec<ReportedCommand>>,
    },
    Review {
        findings: Vec<NewFinding>,
        summary: String,
        commit_subject: String,
        reported: Option<Vec<ReportedCommand>>,
    },
    Pr(PrArtifact),
}

struct Job {
    role: Role,
    task: String,
    expected: Vec<String>,
    configured_validation: Vec<String>,
    /// Whether to keep workspace changes as a commit; `false` discards them.
    commit: bool,
    plan_feedback: Option<String>,
}

impl Orchestrator {
    pub(crate) async fn agent_stage(
        &self,
        ctx: &StageCtx,
        step: &Step,
        model: RoleModel,
        cancel: &CancellationToken,
    ) -> Result<Option<String>> {
        let run = self.db.get_run(&ctx.run_id).await?;
        let repo = self.db.get_repo(run.repo_id).await?;
        let settings = self.db.get_settings().await?;
        let workspace = PathBuf::from(
            run.workspace_path
                .as_deref()
                .context("the run has no workspace; retry Prepare")?,
        );
        let base_sha = run.base_sha.clone().context("the run has no base commit")?;
        if !workspace.exists() {
            bail!("the run workspace {} no longer exists", workspace.display());
        }
        let rdir = run_dir(&self.data_dir, &run.id);
        let artifacts_dir = rdir.join("artifacts");
        let base_config = load_base_config(&rdir)?;
        let runtime = self.runtime.get().await?;

        let job = self
            .build_job(
                &run,
                &repo,
                &settings,
                &base_config,
                step,
                &workspace,
                &base_sha,
            )
            .await?;
        let image = self
            .stage_image(
                ctx, &runtime, &run, &settings, &base_sha, &workspace, cancel,
            )
            .await?;

        ctx.log(
            "info",
            format!(
                "waiting for a container slot (limit {})",
                self.limiter.capacity()
            ),
        );
        let _permit = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(anyhow!(Cancelled)),
            p = self.limiter.acquire() => p,
        };

        let start_sha = git::head_sha(&workspace).await?;
        self.db
            .start_stage(ctx.stage_id, Some(start_sha.clone()))
            .await?;
        self.touch(&run.id).await;
        ctx.log(
            "info",
            format!(
                "{} starting at {} with {} ({})",
                job.role.as_str(),
                short(&start_sha),
                model.model,
                model.thinking
            ),
        );

        std::fs::create_dir_all(&artifacts_dir)
            .with_context(|| format!("creating {}", artifacts_dir.display()))?;
        for name in &job.expected {
            let _ = std::fs::remove_file(artifacts_dir.join(name));
        }

        let pi_dir = rdir.join("pi").join(ctx.stage_id.to_string());
        let outcome = async {
            self.pi_auth
                .prepare_stage_dir(&runtime, &image, &pi_dir)
                .await
                .context("preparing pi credentials")?;
            let allowlist = allowlist(&settings, &repo, &base_config);
            let network = runtime
                .ensure_run_network(&run.id, &allowlist)
                .await
                .context("starting the run network")?;
            let system_prompt = self.system_prompt(&run, &repo, &rdir, job.role).await?;
            let resources = repo
                .settings
                .resources
                .clone()
                .unwrap_or_else(|| settings.resources.clone());
            let spec = AgentContainerSpec {
                run_id: run.id.clone(),
                stage_id: ctx.stage_id,
                image: image.clone(),
                network,
                workspace: workspace.clone(),
                artifacts_dir: artifacts_dir.clone(),
                pi_dir: pi_dir.clone(),
                git_credentials: self
                    .git_credentials(
                        run.overrides.credentials_account_id,
                        &rdir,
                        ctx.stage_id,
                    )
                    .await?,
                extra_mounts: git_mounts(&workspace, &rdir).await?,
                model: model.model.clone(),
                thinking: model.thinking.clone(),
                system_prompt,
                cpus: resources.cpus,
                memory_mb: resources.memory_mb,
            };
            let mut container = runtime
                .start_agent(&spec)
                .await
                .context("starting the agent container")?;
            let result = self
                .converse(ctx, &runtime, &mut container, &job, &artifacts_dir, cancel)
                .await;
            if ctx.usage().is_none()
                && let Ok(Ok(usage)) =
                    tokio::time::timeout(Duration::from_secs(5), container.pi.session_stats()).await
            {
                // Cancelled or failed before settling: still account for what was spent.
                ctx.emit(StageEventBody::Usage { usage });
            }
            if let Some(usage) = ctx.usage()
                && let Err(e) = self.db.set_stage_usage(ctx.stage_id, &usage).await
            {
                tracing::warn!("recording stage usage: {e:#}");
            }
            let crate::runtime::AgentContainer { container_id, pi } = container;
            let _ = tokio::time::timeout(Duration::from_secs(5), pi.shutdown()).await;
            if let Err(e) = runtime.remove_container(&container_id).await {
                tracing::warn!("removing agent container {container_id}: {e:#}");
            }
            result
        }
        .await;
        if pi_dir.exists() {
            if let Err(e) = self.pi_auth.writeback(&pi_dir).await {
                tracing::warn!("pi credential writeback: {e:#}");
            }
            if let Err(e) = std::fs::remove_dir_all(&pi_dir) {
                tracing::warn!("removing {}: {e}", pi_dir.display());
            }
        }
        let collected = outcome?;

        let end_sha = if job.commit {
            let message = commit_message(step, &run.title, &collected);
            match git::commit_all(&workspace, &message).await? {
                Some(sha) => {
                    ctx.log("info", format!("committed {}", short(&sha)));
                    sha
                }
                None => {
                    ctx.log("info", "no changes to commit");
                    start_sha.clone()
                }
            }
        } else {
            if !git::diff_text(&workspace, &start_sha)
                .await?
                .trim()
                .is_empty()
            {
                ctx.log(
                    "warn",
                    format!(
                        "discarding workspace changes made by the {}",
                        job.role.as_str()
                    ),
                );
            }
            git::reset_hard(&workspace, &start_sha).await?;
            start_sha.clone()
        };
        self.persist(ctx, step, &job, collected).await?;
        Ok(Some(end_sha))
    }

    async fn git_credentials(
        &self,
        selected: Option<Id>,
        rdir: &Path,
        stage_id: Id,
    ) -> Result<Option<PathBuf>> {
        let mut accounts = self.db.list_host_accounts().await?;
        // The run-selected account goes first so it claims its host in the per-host dedup below;
        // the rest keep their stable `label, id` order (the sort is stable).
        accounts.sort_by_key(|a| Some(a.id) != selected);
        let mut lines = String::new();
        let mut seen_hosts = std::collections::HashSet::new();
        for account in accounts {
            let Some(url) = git::parse_remote_url(&account.base_url) else {
                continue;
            };
            let token = match super::host_token(account.id).await {
                Ok(t) => t,
                Err(e) => {
                    tracing::warn!("agent credentials: no token for {}: {e:#}", account.label);
                    continue;
                }
            };
            let host = match url.port {
                Some(p) => format!("{}:{p}", url.host),
                None => url.host,
            };
            // One credential per host: git's store helper matches on host only, so extra lines for
            // the same host would never be used.
            if !seen_hosts.insert(host.clone()) {
                continue;
            }
            lines.push_str(&format!(
                "https://{}:{}@{host}\n",
                enc(git::git_username(account.kind)),
                enc(&token),
            ));
        }
        if lines.is_empty() {
            return Ok(None);
        }
        let dir = rdir.join("git-cred").join(stage_id.to_string());
        std::fs::create_dir_all(&dir).with_context(|| format!("creating {}", dir.display()))?;
        let file = dir.join("credentials");
        std::fs::write(&file, lines).with_context(|| format!("writing {}", file.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o600));
        }
        Ok(Some(file))
    }

    async fn converse(
        &self,
        ctx: &StageCtx,
        runtime: &Runtime,
        container: &mut crate::runtime::AgentContainer,
        job: &Job,
        artifacts_dir: &Path,
        cancel: &CancellationToken,
    ) -> Result<Collected> {
        let mut on_event = |body: StageEventBody| ctx.emit(body);
        settle(
            container
                .pi
                .prompt_and_wait(&job.task, cancel, &mut on_event)
                .await?,
        )?;
        let collected = match collect(job, artifacts_dir) {
            Ok(c) => c,
            Err(problems) => {
                ctx.log(
                    "warn",
                    format!(
                        "output files invalid, asking the agent to fix them:\n{}",
                        problems.join("\n")
                    ),
                );
                let fix = tasks::artifact_fix_message(&problems);
                settle(
                    container
                        .pi
                        .prompt_and_wait(&fix, cancel, &mut on_event)
                        .await?,
                )?;
                collect(job, artifacts_dir).map_err(|problems| {
                    anyhow!(
                        "the agent did not produce valid output files:\n{}",
                        problems.join("\n")
                    )
                })?
            }
        };
        for command in &job.configured_validation {
            ctx.log("info", format!("validation: running `{command}`"));
            let result = tokio::select! {
                biased;
                _ = cancel.cancelled() => return Err(anyhow!(Cancelled)),
                r = runtime.exec(&container.container_id, command, VALIDATION_TIMEOUT) => r?,
            };
            let mut output = result.output;
            if result.timed_out {
                output.push_str(&format!(
                    "\n[timed out after {} minutes]",
                    VALIDATION_TIMEOUT.as_secs() / 60
                ));
            }
            let output = tail(&output, VALIDATION_OUTPUT_KEEP).to_owned();
            let level = if result.exit_code == 0 {
                "info"
            } else {
                "warn"
            };
            ctx.log(
                level,
                format!("validation: `{command}` exited with {}", result.exit_code),
            );
            let v = NewValidation {
                command: command.clone(),
                source: "configured".into(),
                exit_code: result.exit_code,
                output,
            };
            self.db
                .insert_validation(&ctx.run_id, ctx.stage_id, v)
                .await?;
        }
        Ok(collected)
    }

    async fn persist(
        &self,
        ctx: &StageCtx,
        step: &Step,
        job: &Job,
        collected: Collected,
    ) -> Result<()> {
        let record_reported = |reported: Option<Vec<ReportedCommand>>| async move {
            for c in reported.unwrap_or_default() {
                let v = NewValidation {
                    command: c.command,
                    source: "agent".into(),
                    exit_code: c.exit_code,
                    output: "(reported by the agent)".into(),
                };
                self.db
                    .insert_validation(&ctx.run_id, ctx.stage_id, v)
                    .await?;
            }
            anyhow::Ok(())
        };
        match collected {
            Collected::Plan { plan, change_type } => {
                let pv = self
                    .db
                    .insert_plan_version(
                        &ctx.run_id,
                        plan,
                        PlanAuthor::Planner,
                        job.plan_feedback.clone(),
                    )
                    .await?;
                ctx.log("info", format!("plan version {} saved", pv.version));
                self.apply_change_type(&ctx.run_id, change_type).await?;
            }
            Collected::Implementation {
                summary, reported, ..
            } => {
                ctx.log("summary", summary);
                record_reported(reported).await?;
            }
            Collected::Review {
                findings,
                summary,
                reported,
                ..
            } => {
                let Step::Reviewer(pass) = step else {
                    bail!("review output from a non-review stage")
                };
                let counts = |s: FindingStatus| findings.iter().filter(|f| f.status == s).count();
                ctx.log(
                    "info",
                    format!(
                        "pass {pass}: {} finding(s) — {} fixed, {} dismissed, {} open",
                        findings.len(),
                        counts(FindingStatus::Fixed),
                        counts(FindingStatus::Dismissed),
                        counts(FindingStatus::Open)
                    ),
                );
                self.db
                    .insert_findings(&ctx.run_id, ctx.stage_id, *pass, findings)
                    .await?;
                ctx.log("summary", summary);
                record_reported(reported).await?;
            }
            Collected::Pr(pr) => {
                let patch = RunPatch {
                    pr_title: Some(pr.title),
                    pr_body: Some(pr.body),
                    ..Default::default()
                };
                self.db.update_run(&ctx.run_id, patch).await?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn build_job(
        &self,
        run: &Run,
        repo: &Repo,
        settings: &GlobalSettings,
        base_config: &RepoConfig,
        step: &Step,
        workspace: &Path,
        base_sha: &str,
    ) -> Result<Job> {
        let ctx = tasks::RunContext {
            title: run.title.clone(),
            prompt: run.prompt.clone(),
            base_branch: run.base_branch.clone(),
            base_sha: base_sha.to_owned(),
            branch: run.branch.clone(),
        };
        let validation = validation_commands(repo, base_config);
        let current_diff = || async {
            let diff = git::diff_text(workspace, base_sha).await?;
            anyhow::Ok(Some(diff).filter(|d| !d.trim().is_empty()))
        };
        let plan = || async {
            self.db
                .latest_plan(&run.id)
                .await?
                .map(|p| p.content)
                .context("the run has no plan")
        };
        let feedback = |id: Option<Id>| async move {
            match id {
                Some(id) => self.db.get_feedback(id).await.map(Some),
                None => Ok(None),
            }
        };
        Ok(match step {
            Step::Planner(params) => {
                let change_feedback = feedback(params.change_feedback_id).await?;
                let input = tasks::PlannerInput {
                    previous_plan: self.db.latest_plan(&run.id).await?.map(|p| p.content),
                    plan_feedback: params.plan_feedback.clone(),
                    diff: current_diff().await?,
                    change_feedback: change_feedback.clone(),
                };
                Job {
                    role: Role::Planner,
                    task: tasks::planner_task(&ctx, &input),
                    expected: vec![tasks::PLAN_FILE.into()],
                    configured_validation: Vec::new(),
                    commit: false,
                    plan_feedback: params
                        .plan_feedback
                        .clone()
                        .or_else(|| change_feedback.map(|f| feedback_text(&f))),
                }
            }
            Step::Implementer(params) => {
                let input = tasks::ImplementerInput {
                    plan: plan().await?,
                    change_feedback: feedback(params.change_feedback_id).await?,
                    diff: current_diff().await?,
                    validation_commands: validation.clone(),
                };
                let mut expected = vec![
                    tasks::IMPLEMENTATION_SUMMARY_FILE.to_owned(),
                    tasks::COMMIT_SUBJECT_FILE.to_owned(),
                ];
                if validation.is_empty() {
                    expected.push(tasks::VALIDATION_COMMANDS_FILE.into());
                }
                Job {
                    role: Role::Implementer,
                    task: tasks::implementer_task(&ctx, &input),
                    expected,
                    configured_validation: validation,
                    commit: true,
                    plan_feedback: None,
                }
            }
            Step::Reviewer(pass) => {
                let (previous_findings, validation_failures, change_feedback) =
                    self.review_context(&run.id, *pass).await?;
                let input = tasks::ReviewerInput {
                    plan: plan().await?,
                    pass: *pass,
                    max_passes: rules::effective_max_passes(settings, repo, run).max(*pass),
                    diff: current_diff().await?.unwrap_or_default(),
                    previous_findings,
                    validation_failures,
                    change_feedback,
                    validation_commands: validation.clone(),
                };
                let mut expected = vec![
                    tasks::findings_file(*pass),
                    tasks::review_summary_file(*pass),
                    tasks::COMMIT_SUBJECT_FILE.to_owned(),
                ];
                if validation.is_empty() {
                    expected.push(tasks::VALIDATION_COMMANDS_FILE.into());
                }
                Job {
                    role: Role::Reviewer,
                    task: tasks::reviewer_task(&ctx, &input),
                    expected,
                    configured_validation: validation,
                    commit: true,
                    plan_feedback: None,
                }
            }
            Step::PrWriter => {
                let (open_findings, validations) = self.pr_context(&run.id).await?;
                let input = tasks::PrWriterInput {
                    plan: plan().await?,
                    diff: current_diff().await?.unwrap_or_default(),
                    open_findings,
                    validations,
                };
                Job {
                    role: Role::PrWriter,
                    task: tasks::pr_writer_task(&ctx, &input),
                    expected: vec![tasks::PR_FILE.into()],
                    configured_validation: Vec::new(),
                    commit: false,
                    plan_feedback: None,
                }
            }
            Step::Prepare | Step::Push => bail!("{step:?} is not an agent stage"),
        })
    }

    async fn review_loop(&self, run_id: &str) -> Result<(Option<Stage>, Vec<Stage>)> {
        let stages = self.db.list_stages(run_id).await?;
        let ok = |s: &&Stage| s.status == StageStatus::Succeeded;
        let implementer_idx = stages
            .iter()
            .rposition(|s| s.kind == StageKind::Implementer && s.status == StageStatus::Succeeded);
        let implementer = implementer_idx.map(|i| stages[i].clone());
        let start = implementer_idx.map_or(0, |i| i + 1);
        let passes = stages[start..]
            .iter()
            .filter(ok)
            .filter(|s| s.kind == StageKind::Reviewer)
            .cloned()
            .collect();
        Ok((implementer, passes))
    }

    async fn review_context(
        &self,
        run_id: &str,
        pass: u32,
    ) -> Result<(Vec<Finding>, Vec<ValidationResult>, Option<ChangeFeedback>)> {
        let (implementer, passes) = self.review_loop(run_id).await?;
        let earlier: Vec<&Stage> = passes.iter().filter(|s| s.iteration < pass).collect();
        let mut findings = Vec::new();
        for s in &earlier {
            findings.extend(self.db.stage_findings(s.id).await?);
        }
        let previous = earlier
            .iter()
            .rev()
            .find(|s| s.iteration == pass - 1)
            .copied()
            .or(implementer.as_ref());
        let failures = match previous {
            Some(s) => self
                .db
                .stage_validations(s.id)
                .await?
                .into_iter()
                .filter(|v| !v.ok)
                .collect(),
            None => Vec::new(),
        };
        let change_feedback = match &implementer {
            Some(s) => match self.db.stage_params(s.id).await?.change_feedback_id {
                Some(id) => Some(self.db.get_feedback(id).await?),
                None => None,
            },
            None => None,
        };
        Ok((findings, failures, change_feedback))
    }

    async fn pr_context(&self, run_id: &str) -> Result<(Vec<Finding>, Vec<ValidationResult>)> {
        let (implementer, passes) = self.review_loop(run_id).await?;
        let open = match passes.last() {
            Some(s) => self
                .db
                .stage_findings(s.id)
                .await?
                .into_iter()
                .filter(|f| f.status == FindingStatus::Open)
                .collect(),
            None => Vec::new(),
        };
        let validations = match passes.last().or(implementer.as_ref()) {
            Some(s) => self.db.stage_validations(s.id).await?,
            None => Vec::new(),
        };
        Ok((open, validations))
    }

    async fn system_prompt(
        &self,
        run: &Run,
        repo: &Repo,
        rdir: &Path,
        role: Role,
    ) -> Result<String> {
        let sources = PromptSources {
            run_override: prompts::run_override(&run.overrides.prompts, role).map(str::to_owned),
            repo_file: repo_config::prompt_override(&rdir.join("base"), role)?,
            repo_stored: self
                .db
                .latest_prompt(role, PromptScope::Repo, Some(repo.id))
                .await?,
            global_stored: self
                .db
                .latest_prompt(role, PromptScope::Global, None)
                .await?,
        };
        Ok(prompts::resolve_system_prompt(role, sources))
    }

    #[allow(clippy::too_many_arguments)]
    async fn stage_image(
        &self,
        ctx: &StageCtx,
        runtime: &Runtime,
        run: &Run,
        settings: &GlobalSettings,
        base_sha: &str,
        workspace: &Path,
        cancel: &CancellationToken,
    ) -> Result<String> {
        if let Some(tag) = self.db.run_image(&run.id).await?
            && image::image_id(&runtime.docker, &tag).await?.is_some()
        {
            return Ok(tag);
        }
        ctx.log(
            "warn",
            "the run's agent image is missing; rebuilding it from the base commit",
        );
        let src = run_dir(&self.data_dir, &run.id).join("image-src");
        super::workspace::export_commit(workspace, base_sha, &src).await?;
        let log = |line: String| ctx.log("info", line);
        let spec = ImageSpec {
            workspace: src.clone(),
            pi_version: settings.pi_version.clone(),
        };
        let result = tokio::select! {
            biased;
            _ = cancel.cancelled() => Err(anyhow!(Cancelled)),
            r = runtime.ensure_agent_image(&spec, &log) => r,
        };
        let _ = std::fs::remove_dir_all(&src);
        let tag = result?;
        self.db
            .update_run(
                &run.id,
                RunPatch {
                    image: Some(tag.clone()),
                    ..Default::default()
                },
            )
            .await?;
        Ok(tag)
    }
}

fn settle(settled: Settled) -> Result<()> {
    match settled {
        Settled::Completed => Ok(()),
        Settled::Cancelled => Err(anyhow!(Cancelled)),
        Settled::Aborted => bail!("the agent run was aborted"),
    }
}

fn collect(job: &Job, dir: &Path) -> Result<Collected, Problems> {
    let reported = |problems: &mut Problems| -> Option<Vec<ReportedCommand>> {
        if !job.configured_validation.is_empty() {
            return None;
        }
        let name = tasks::VALIDATION_COMMANDS_FILE;
        match artifacts::read(dir, name)
            .and_then(|t| artifacts::parse_validation_commands(name, &t))
        {
            Ok(c) => Some(c),
            Err(p) => {
                problems.extend(p);
                None
            }
        }
    };
    let mut problems = Problems::new();
    let collected = match job.role {
        Role::Planner => artifacts::markdown(dir, tasks::PLAN_FILE)
            .map(|plan| Collected::Plan {
                plan,
                change_type: artifacts::read(dir, tasks::CHANGE_TYPE_FILE)
                    .ok()
                    .and_then(|t| ChangeType::parse(&t))
                    .unwrap_or_default(),
            })
            .map_err(|p| problems.extend(p))
            .ok(),
        Role::Implementer => {
            let summary = artifacts::markdown(dir, tasks::IMPLEMENTATION_SUMMARY_FILE)
                .map_err(|p| problems.extend(p))
                .ok();
            let reported = reported(&mut problems);
            let commit_subject = artifacts::read(dir, tasks::COMMIT_SUBJECT_FILE)
                .unwrap_or_default();
            summary.map(|summary| Collected::Implementation {
                summary,
                commit_subject,
                reported,
            })
        }
        Role::Reviewer => {
            let pass_files = job
                .expected
                .iter()
                .find(|n| n.starts_with("findings-pass-"))
                .cloned()
                .unwrap_or_default();
            let summary_file = job
                .expected
                .iter()
                .find(|n| n.starts_with("review-summary-pass-"))
                .cloned()
                .unwrap_or_default();
            let findings = artifacts::read(dir, &pass_files)
                .and_then(|t| artifacts::parse_findings(&pass_files, &t))
                .map_err(|p| problems.extend(p))
                .ok();
            let summary = artifacts::markdown(dir, &summary_file)
                .map_err(|p| problems.extend(p))
                .ok();
            let reported = reported(&mut problems);
            let commit_subject = artifacts::read(dir, tasks::COMMIT_SUBJECT_FILE)
                .unwrap_or_default();
            match (findings, summary) {
                (Some(findings), Some(summary)) => Some(Collected::Review {
                    findings,
                    summary,
                    commit_subject,
                    reported,
                }),
                _ => None,
            }
        }
        Role::PrWriter => artifacts::read(dir, tasks::PR_FILE)
            .and_then(|t| artifacts::parse_pr(tasks::PR_FILE, &t))
            .map(Collected::Pr)
            .map_err(|p| problems.extend(p))
            .ok(),
    };
    match collected {
        Some(c) if problems.is_empty() => Ok(c),
        _ => Err(problems),
    }
}

fn validation_commands(repo: &Repo, config: &RepoConfig) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for c in repo
        .settings
        .validation_commands
        .iter()
        .chain(&config.validation_commands)
    {
        let c = c.trim();
        if !c.is_empty() && !out.iter().any(|o| o == c) {
            out.push(c.to_owned());
        }
    }
    out
}

fn allowlist(settings: &GlobalSettings, repo: &Repo, config: &RepoConfig) -> Vec<String> {
    settings
        .default_allowlist
        .iter()
        .chain(&repo.settings.allowlist)
        .chain(&config.network_allow)
        .cloned()
        .collect()
}

pub(crate) fn load_base_config(rdir: &Path) -> Result<RepoConfig> {
    repo_config::load(&rdir.join("base"))
}

/// Percent-encodes a credential component so it is safe inside a `.git-credentials` URL line.
fn enc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(b as char)
            }
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

async fn git_mounts(workspace: &Path, rdir: &Path) -> Result<Vec<Mount>> {
    let mut mounts = vec![Mount {
        host: workspace.join(".git"),
        container: format!("{CONTAINER_WORKSPACE}/.git"),
        read_only: true,
    }];
    // Mount at the path git reports (the one recorded in the worktree's `.git` file); compare
    // canonical paths to tell clones (common dir inside the workspace) from worktrees.
    let common = git::common_dir(workspace).await?;
    let canonical = common.canonicalize().unwrap_or_else(|_| common.clone());
    let ws = workspace
        .canonicalize()
        .unwrap_or_else(|_| workspace.to_path_buf());
    if canonical.starts_with(&ws) {
        return Ok(mounts);
    }
    if cfg!(windows) {
        // A Windows host path is not a valid container path: point a generated gitfile at a
        // fixed mount of the common dir instead.
        let git_dir = git::git_dir(workspace).await?;
        if let Some(gitfile) = container_gitfile(&common, &git_dir) {
            let file = rdir.join("container.git");
            std::fs::write(&file, gitfile)
                .with_context(|| format!("writing {}", file.display()))?;
            mounts[0].host = file;
            mounts.push(Mount {
                host: common,
                container: CONTAINER_GIT_COMMON.to_owned(),
                read_only: true,
            });
            return Ok(mounts);
        }
    }
    mounts.push(Mount {
        host: canonical,
        container: common.to_string_lossy().into_owned(),
        read_only: true,
    });
    Ok(mounts)
}

/// Text of a `.git` file that points a worktree at the common dir mounted in the container.
fn container_gitfile(common: &Path, git_dir: &Path) -> Option<String> {
    let rel = git_dir.strip_prefix(common).ok()?;
    let rel: Vec<_> = rel
        .components()
        .map(|c| c.as_os_str().to_string_lossy())
        .collect();
    Some(format!(
        "gitdir: {CONTAINER_GIT_COMMON}/{}\n",
        rel.join("/")
    ))
}

fn feedback_text(fb: &ChangeFeedback) -> String {
    let mut s = fb.summary.clone();
    for c in &fb.comments {
        if !s.is_empty() {
            s.push('\n');
        }
        s.push_str(&format!("{}:{}: {}", c.file, c.line, c.body.trim()));
    }
    s
}

/// Builds a short, single-line commit subject per stage. Each agent reports its
/// own concise subject; we fall back to the run title (first line, truncated)
/// when it is missing so every commit still has a meaningful message.
fn commit_message(_step: &Step, title: &str, collected: &Collected) -> String {
    let reported = match collected {
        Collected::Implementation { commit_subject, .. }
        | Collected::Review { commit_subject, .. } => commit_subject.trim(),
        _ => "",
    };
    let subject = reported.lines().next().unwrap_or_default().trim();
    if !subject.is_empty() {
        return truncate_subject(subject);
    }
    let fallback = title.trim().lines().next().unwrap_or_default().trim();
    truncate_subject(fallback)
}

/// Clamps a commit subject to a sensible one-line length on a char boundary.
fn truncate_subject(s: &str) -> String {
    const MAX: usize = 72;
    if s.chars().count() <= MAX {
        return s.to_owned();
    }
    let truncated: String = s.chars().take(MAX - 1).collect();
    format!("{}\u{2026}", truncated.trim_end())
}

fn short(sha: &str) -> &str {
    &sha[..sha.len().min(10)]
}

fn tail(s: &str, max: usize) -> &str {
    let mut start = s.len().saturating_sub(max);
    while !s.is_char_boundary(start) {
        start += 1;
    }
    &s[start..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn container_gitfile_points_into_common_mount() {
        assert_eq!(
            container_gitfile(Path::new("/r/.git"), Path::new("/r/.git/worktrees/run-1")),
            Some("gitdir: /sleepy-dev/git/worktrees/run-1\n".to_owned())
        );
    }

    #[test]
    fn container_gitfile_none_outside_common_dir() {
        assert_eq!(
            container_gitfile(Path::new("/r/.git"), Path::new("/other/worktrees/run-1")),
            None
        );
    }
}
