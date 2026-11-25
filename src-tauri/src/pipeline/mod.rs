//! Run orchestration.
//!
//! ```text
//! create_run → Prepare (workspace, image, network) → Planner ─▶ AwaitingPlanReview
//!   plan_feedback ─▶ Planner (new plan version)        edit_plan ─▶ user plan version
//!   approve_plan  ─▶ Implementer → validation → Reviewer pass 1..N (fresh container each)
//!                    pass is clean when it reports no `fixed`/`open` findings and validation passes;
//!                    stop at first clean pass or at the pass cap ─▶ AwaitingChangeReview
//!   reject_changes(implementer) ─▶ Implementer(feedback) → review loop (pass counter resets)
//!   reject_changes(planner)     ─▶ Planner(feedback, diff, old plan) ─▶ AwaitingPlanReview
//!   approve_changes ─▶ PrWriter ─▶ AwaitingPrApproval ─approve_pr▶ Push + create PR ─▶ Completed
//!   any stage failure / cancel_stage ─▶ Failed ─retry_stage▶ same stage again
//!   abandon_run (any non-terminal status) ─▶ Abandoned
//! ```
//!
//! - Each run has at most one background task (`drive`) with its own `CancellationToken`; it runs
//!   stages until the run waits for the user, completes or fails. User actions validate the run
//!   status (`rules::check`) and start the next task.
//! - Every stage is a row in `stages` with its inputs (`StageParams`), so it can be retried. Agent
//!   stages start from a known commit (`stage.start_sha`); the host commits the implementer's and
//!   reviewers' changes on success (`jobless-developer: <stage> (run <id>)`, `stage.end_sha`). The
//!   planner and PR writer must not change code: their workspace changes are discarded. Retry =
//!   reset to `start_sha` and re-run the stage (a failed Prepare reuses or recreates the workspace).
//! - Agent stage lifecycle (`stage.rs`): wait for a container slot → record start sha → clear the
//!   stage's expected artifacts → `PiAuth::prepare_stage_dir` → ensure image + run network →
//!   start the agent (git metadata mounted read-only) → `prompt_and_wait` with live `stage-event`s
//!   (non-delta events persisted) → validate artifacts (one fix-up prompt in the same session on
//!   missing/invalid output, then fail) → validation → usage → remove container → auth writeback →
//!   commit / discard → persist results (plan version, findings, PR text).
//! - Agent containers share a global semaphore (`max_concurrent_containers`, resized on settings
//!   save); validation runs inside the stage's container and so needs no extra slot.
//! - Validation: configured commands (repo settings ∪ `.jobless-developer/config.toml`) run via
//!   `exec` in the stage's container after pi settles; if none are configured, the implementer /
//!   reviewer report the commands they ran in `validation-commands.json` (source `agent`).
//!   Implementer failures are handed to review pass 1; a reviewer pass with failures is not clean.
//! - The image is built at Prepare from the fresh checkout and recorded on the run; if it was
//!   pruned meanwhile it is rebuilt from an export of the base commit, never from agent-written
//!   files. `.jobless-developer/` (validation, network, prompts) is likewise read from a snapshot
//!   taken at Prepare.
//! - Cleanup: containers are removed when each stage ends, stage pi dirs (credential copies) after
//!   writeback; the run network is torn down when the run completes, fails or is abandoned (and
//!   recreated lazily); the workspace is deleted after the PR is opened, or on
//!   `delete_run_workspace`. DB history and artifacts are kept.
//! - Usage per stage from pi `get_session_stats`; `run-updated` on every run/stage change; macOS
//!   notification when a run needs review (plan, changes, PR), fails, or its PR is opened.

pub mod artifacts;
pub mod limiter;
pub mod rules;
mod stage;
mod workspace;

pub(crate) use workspace::host_token;

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use tokio_util::sync::CancellationToken;

use crate::db::{Database, RunPatch, StageParams};
use crate::git;
use crate::pi::PiAuth;
use crate::state::{LazyRuntime, run_dir};
use crate::types::*;
use limiter::ContainerLimiter;
use rules::{Action, ReviewNext};

/// Receives UI-facing notifications (Tauri events + macOS notifications in the app).
pub trait EventSink: Send + Sync + 'static {
    /// `run-updated`
    fn run_updated(&self, run: &Run);
    /// `stage-event`
    fn stage_event(&self, event: &StageEvent);
    /// macOS notification.
    fn notify(&self, title: &str, body: &str);
}

/// The stage was cancelled by the user.
#[derive(Debug)]
pub struct Cancelled;

impl std::fmt::Display for Cancelled {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("cancelled")
    }
}

impl std::error::Error for Cancelled {}

/// One unit of pipeline work (becomes one stage row).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    Prepare,
    Planner(StageParams),
    Implementer(StageParams),
    Reviewer(u32),
    PrWriter,
    Push,
}

impl Step {
    fn kind(&self) -> StageKind {
        match self {
            Step::Prepare => StageKind::Prepare,
            Step::Planner(_) => StageKind::Planner,
            Step::Implementer(_) => StageKind::Implementer,
            Step::Reviewer(_) => StageKind::Reviewer,
            Step::PrWriter => StageKind::PrWriter,
            Step::Push => StageKind::Push,
        }
    }

    fn role(&self) -> Option<Role> {
        match self {
            Step::Planner(_) => Some(Role::Planner),
            Step::Implementer(_) => Some(Role::Implementer),
            Step::Reviewer(_) => Some(Role::Reviewer),
            Step::PrWriter => Some(Role::PrWriter),
            Step::Prepare | Step::Push => None,
        }
    }

    fn status(&self) -> RunStatus {
        match self {
            Step::Prepare | Step::Planner(_) => RunStatus::Planning,
            Step::Implementer(_) => RunStatus::Implementing,
            Step::Reviewer(_) => RunStatus::Reviewing,
            Step::PrWriter => RunStatus::WritingPr,
            Step::Push => RunStatus::Pushing,
        }
    }

    fn params(&self) -> StageParams {
        match self {
            Step::Planner(p) | Step::Implementer(p) => p.clone(),
            _ => StageParams::default(),
        }
    }

    fn from_stage(stage: &Stage, params: StageParams) -> Self {
        match stage.kind {
            StageKind::Prepare => Step::Prepare,
            StageKind::Planner => Step::Planner(params),
            StageKind::Implementer => Step::Implementer(params),
            StageKind::Reviewer => Step::Reviewer(stage.iteration.max(1)),
            StageKind::PrWriter => Step::PrWriter,
            StageKind::Push => Step::Push,
        }
    }

    /// Commit message label.
    fn label(&self) -> String {
        match self {
            Step::Reviewer(n) => format!("reviewer pass {n}"),
            other => enum_label(&other.kind()),
        }
    }
}

fn enum_label<T: serde::Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// Where a background task starts.
enum Start {
    Step(Step),
    /// The last stage succeeded but the follow-up transition did not happen (failure between
    /// stages); continue as if it had just finished.
    After(Step, Box<Stage>),
}

struct ActiveRun {
    generation: u64,
    cancel: CancellationToken,
    finished: CancellationToken,
}

/// Exclusive right to start a background task for a run; released on drop unless launched.
struct Reservation {
    orch: Arc<Orchestrator>,
    run_id: RunId,
    generation: u64,
    cancel: CancellationToken,
    finished: CancellationToken,
    launched: bool,
}

impl Drop for Reservation {
    fn drop(&mut self) {
        if !self.launched {
            self.orch.release(&self.run_id, self.generation);
            self.finished.cancel();
        }
    }
}

pub struct Orchestrator {
    pub(crate) data_dir: PathBuf,
    pub(crate) db: Database,
    pub(crate) runtime: Arc<LazyRuntime>,
    pub(crate) pi_auth: Arc<PiAuth>,
    pub(crate) sink: Arc<dyn EventSink>,
    pub(crate) limiter: ContainerLimiter,
    active: Mutex<HashMap<RunId, ActiveRun>>,
    generation: AtomicU64,
    partials: stage::Partials,
}

impl Orchestrator {
    pub fn new(
        data_dir: PathBuf,
        db: Database,
        runtime: Arc<LazyRuntime>,
        pi_auth: Arc<PiAuth>,
        sink: Arc<dyn EventSink>,
        max_containers: u32,
    ) -> Self {
        Self {
            data_dir,
            db,
            runtime,
            pi_auth,
            sink,
            limiter: ContainerLimiter::new(max_containers),
            active: Mutex::new(HashMap::new()),
            generation: AtomicU64::new(0),
            partials: stage::Partials::default(),
        }
    }

    /// Apply a new `max_concurrent_containers`.
    pub fn set_container_capacity(&self, capacity: u32) {
        self.limiter.set_capacity(capacity);
    }

    pub fn is_active(&self, run_id: &str) -> bool {
        self.active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .contains_key(run_id)
    }

    /// In-progress assistant text/thinking of a running stage; for other stages it is empty, with
    /// `seq` at the latest allocated event (all events of a finished stage are persisted by then).
    pub fn stage_partial(&self, stage_id: Id) -> StagePartial {
        let partials = self.partials.lock().unwrap_or_else(|e| e.into_inner());
        partials
            .get(&stage_id)
            .cloned()
            .unwrap_or_else(|| StagePartial {
                seq: self.db.last_event_seq(),
                ..Default::default()
            })
    }

    // ---- user actions --------------------------------------------------------------------------

    /// Create the run and start Prepare → Planner in the background.
    pub async fn create_run(self: &Arc<Self>, input: CreateRunInput) -> Result<Run> {
        let repo = self.db.get_repo(input.repo_id).await?;
        let prompt = input.prompt.trim();
        if prompt.is_empty() {
            bail!("the prompt is empty");
        }
        let base_branch = input.base_branch.trim();
        if base_branch.is_empty() {
            bail!("pick a base branch");
        }
        if let Some(n) = input.overrides.review_max_passes {
            validate_max_passes(n)?;
        }
        let settings = self.db.get_settings().await?;
        let id = new_run_id();
        let title = rules::run_title(input.title.as_deref(), prompt);
        let pattern = repo
            .settings
            .branch_pattern
            .as_deref()
            .filter(|p| !p.trim().is_empty())
            .unwrap_or(&settings.branch_pattern);
        let branch = rules::branch_name(pattern, &id, &rules::slugify(&title))?;
        let now = crate::db::now();
        let run = Run {
            id: id.clone(),
            repo_id: repo.id,
            repo_name: repo.name.clone(),
            title,
            prompt: prompt.to_owned(),
            status: RunStatus::Planning,
            base_branch: base_branch.to_owned(),
            base_sha: None,
            branch,
            workspace_path: None,
            overrides: input.overrides,
            review_pass: 0,
            pr_title: None,
            pr_body: None,
            pr_draft: false,
            pr_url: None,
            error: None,
            usage: Usage::default(),
            created_at: now.clone(),
            updated_at: now,
        };
        let run = self.db.insert_run(&run).await?;
        let reservation = self.reserve(&id)?;
        self.sink.run_updated(&run);
        self.launch(reservation, Start::Step(Step::Prepare));
        Ok(run)
    }

    pub async fn approve_plan(self: &Arc<Self>, run_id: &str) -> Result<()> {
        let reservation = self.reserve(run_id)?;
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::ApprovePlan, &run)?;
        if self.db.latest_plan(run_id).await?.is_none() {
            bail!("the run has no plan to approve");
        }
        self.begin(reservation, Step::Implementer(StageParams::default()))
            .await
    }

    pub async fn edit_plan(&self, run_id: &str, content: String) -> Result<PlanVersion> {
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::EditPlan, &run)?;
        if content.trim().is_empty() {
            bail!("the plan is empty");
        }
        if self.is_active(run_id) {
            bail!("the run is busy");
        }
        let plan = self
            .db
            .insert_plan_version(run_id, content, PlanAuthor::User, None)
            .await?;
        self.touch(run_id).await;
        Ok(plan)
    }

    pub async fn plan_feedback(self: &Arc<Self>, run_id: &str, feedback: String) -> Result<()> {
        let reservation = self.reserve(run_id)?;
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::PlanFeedback, &run)?;
        if feedback.trim().is_empty() {
            bail!("the feedback is empty");
        }
        let params = StageParams {
            plan_feedback: Some(feedback.trim().to_owned()),
            change_feedback_id: None,
        };
        self.begin(reservation, Step::Planner(params)).await
    }

    pub async fn approve_changes(self: &Arc<Self>, run_id: &str) -> Result<()> {
        let reservation = self.reserve(run_id)?;
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::ApproveChanges, &run)?;
        self.begin(reservation, Step::PrWriter).await
    }

    pub async fn reject_changes(
        self: &Arc<Self>,
        run_id: &str,
        input: ChangeFeedbackInput,
    ) -> Result<()> {
        let reservation = self.reserve(run_id)?;
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::RejectChanges, &run)?;
        let mut input = input;
        input.summary = input.summary.trim().to_owned();
        input
            .comments
            .retain(|c| !c.body.trim().is_empty() && !c.file.trim().is_empty());
        if input.summary.is_empty() && input.comments.is_empty() {
            bail!("add a summary or at least one line comment");
        }
        let fb = self.db.insert_feedback(run_id, &input).await?;
        let params = StageParams {
            plan_feedback: None,
            change_feedback_id: Some(fb.id),
        };
        let step = match input.target {
            FeedbackTarget::Implementer => Step::Implementer(params),
            FeedbackTarget::Planner => Step::Planner(params),
        };
        self.begin(reservation, step).await
    }

    pub async fn update_pr(
        &self,
        run_id: &str,
        title: String,
        body: String,
        draft: bool,
    ) -> Result<Run> {
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::UpdatePr, &run)?;
        let title = title.trim();
        if title.is_empty() {
            bail!("the pull request title is empty");
        }
        if title.contains('\n') {
            bail!("the pull request title must be a single line");
        }
        let patch = RunPatch {
            pr_title: Some(title.to_owned()),
            pr_body: Some(body),
            pr_draft: Some(draft),
            ..Default::default()
        };
        let run = self.db.update_run(run_id, patch).await?;
        self.sink.run_updated(&run);
        Ok(run)
    }

    pub async fn approve_pr(self: &Arc<Self>, run_id: &str) -> Result<()> {
        let reservation = self.reserve(run_id)?;
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::ApprovePr, &run)?;
        if run.pr_title.as_deref().is_none_or(|t| t.trim().is_empty()) {
            bail!("the pull request has no title");
        }
        self.begin(reservation, Step::Push).await
    }

    pub async fn cancel_stage(&self, run_id: &str) -> Result<()> {
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::CancelStage, &run)?;
        let token = self
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(run_id)
            .map(|a| a.cancel.clone());
        match token {
            Some(token) => token.cancel(),
            None => {
                // No task (should not happen): make the run retryable.
                let run = self
                    .db
                    .update_run(
                        run_id,
                        RunPatch {
                            status: Some(RunStatus::Failed),
                            error: Some(Some("cancelled".into())),
                            ..Default::default()
                        },
                    )
                    .await?;
                self.sink.run_updated(&run);
            }
        }
        Ok(())
    }

    pub async fn retry_stage(self: &Arc<Self>, run_id: &str) -> Result<()> {
        let reservation = self.reserve(run_id)?;
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::RetryStage, &run)?;
        let stages = self.db.list_stages(run_id).await?;
        let start = match stages.last() {
            None => Start::Step(Step::Prepare),
            Some(stage) => {
                let step = Step::from_stage(stage, self.db.stage_params(stage.id).await?);
                if stage.status == StageStatus::Succeeded {
                    Start::After(step, Box::new(stage.clone()))
                } else {
                    if let (Some(sha), Some(ws)) = (&stage.start_sha, &run.workspace_path) {
                        git::reset_hard(std::path::Path::new(ws), sha)
                            .await
                            .with_context(|| format!("resetting the workspace to {sha}"))?;
                    }
                    Start::Step(step)
                }
            }
        };
        let status = match &start {
            Start::Step(step) | Start::After(step, _) => step.status(),
        };
        let run = self
            .db
            .update_run(
                run_id,
                RunPatch {
                    status: Some(status),
                    error: Some(None),
                    ..Default::default()
                },
            )
            .await?;
        self.sink.run_updated(&run);
        self.launch(reservation, start);
        Ok(())
    }

    /// Cancel anything running and mark the run abandoned. The workspace is kept.
    pub async fn abandon_run(&self, run_id: &str) -> Result<()> {
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::Abandon, &run)?;
        let active = self
            .active
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(run_id)
            .map(|a| (a.cancel.clone(), a.finished.clone()));
        if let Some((cancel, finished)) = active {
            cancel.cancel();
            if tokio::time::timeout(Duration::from_secs(90), finished.cancelled())
                .await
                .is_err()
            {
                tracing::warn!(
                    "run {run_id} did not stop within 90s after cancel; abandoning anyway"
                );
            }
        }
        let run = self
            .db
            .update_run(
                run_id,
                RunPatch {
                    status: Some(RunStatus::Abandoned),
                    ..Default::default()
                },
            )
            .await?;
        self.sink.run_updated(&run);
        self.teardown_network(run_id).await;
        Ok(())
    }

    pub async fn delete_run_workspace(&self, run_id: &str) -> Result<()> {
        let run = self.db.get_run(run_id).await?;
        rules::check(Action::DeleteWorkspace, &run)?;
        if self.is_active(run_id) {
            bail!("the run is still stopping; try again in a moment");
        }
        self.remove_workspace(&run).await?;
        self.touch(run_id).await;
        Ok(())
    }

    /// Structured diff of the run branch (incl. uncommitted changes) against the base commit.
    pub async fn get_diff(&self, run_id: &str) -> Result<Vec<FileDiff>> {
        let run = self.db.get_run(run_id).await?;
        let (Some(ws), Some(base)) = (&run.workspace_path, &run.base_sha) else {
            bail!("the run has no workspace");
        };
        let ws = std::path::Path::new(ws);
        if !ws.exists() {
            bail!("the run workspace was deleted");
        }
        git::diff(ws, base).await
    }

    /// Delete everything a run left on disk (workspace, run dir) and its Docker network; used
    /// when its repo is deleted. The run must not be working.
    pub async fn purge_run_files(&self, run: &Run) -> Result<()> {
        if self.is_active(&run.id) {
            bail!("run {} is still working", run.id);
        }
        self.remove_workspace(run).await?;
        self.teardown_network(&run.id).await;
        let dir = run_dir(&self.data_dir, &run.id);
        if dir.exists() {
            tokio::fs::remove_dir_all(&dir)
                .await
                .with_context(|| format!("removing {}", dir.display()))?;
        }
        Ok(())
    }

    // ---- background task management ------------------------------------------------------------

    fn reserve(self: &Arc<Self>, run_id: &str) -> Result<Reservation> {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active.contains_key(run_id) {
            bail!("the run is busy; wait for the current step to finish");
        }
        let generation = self.generation.fetch_add(1, Ordering::Relaxed);
        let cancel = CancellationToken::new();
        let finished = CancellationToken::new();
        active.insert(
            run_id.to_owned(),
            ActiveRun {
                generation,
                cancel: cancel.clone(),
                finished: finished.clone(),
            },
        );
        Ok(Reservation {
            orch: self.clone(),
            run_id: run_id.to_owned(),
            generation,
            cancel,
            finished,
            launched: false,
        })
    }

    fn release(&self, run_id: &str, generation: u64) {
        let mut active = self.active.lock().unwrap_or_else(|e| e.into_inner());
        if active
            .get(run_id)
            .is_some_and(|a| a.generation == generation)
        {
            active.remove(run_id);
        }
    }

    /// Set the step's working status (so the UI reflects the action at once) and launch it.
    async fn begin(self: &Arc<Self>, reservation: Reservation, step: Step) -> Result<()> {
        let run = self
            .db
            .update_run(
                &reservation.run_id,
                RunPatch {
                    status: Some(step.status()),
                    error: Some(None),
                    ..Default::default()
                },
            )
            .await?;
        self.sink.run_updated(&run);
        self.launch(reservation, Start::Step(step));
        Ok(())
    }

    fn launch(self: &Arc<Self>, mut reservation: Reservation, start: Start) {
        reservation.launched = true;
        let orch = self.clone();
        let run_id = reservation.run_id.clone();
        let (generation, cancel, finished) = (
            reservation.generation,
            reservation.cancel.clone(),
            reservation.finished.clone(),
        );
        drop(reservation);
        tokio::spawn(async move {
            orch.clone().drive(run_id.clone(), start, cancel).await;
            orch.release(&run_id, generation);
            finished.cancel();
        });
    }

    async fn drive(self: Arc<Self>, run_id: RunId, start: Start, cancel: CancellationToken) {
        let mut next = match start {
            Start::Step(step) => Some(step),
            Start::After(step, stage) => self.continue_after(&run_id, &step, &stage).await,
        };
        while let Some(step) = next {
            if cancel.is_cancelled() {
                self.fail_run(&run_id, &anyhow!(Cancelled)).await;
                return;
            }
            next = match self.run_step(&run_id, &step, &cancel).await {
                Ok(stage) => self.continue_after(&run_id, &step, &stage).await,
                Err(e) => {
                    self.fail_run(&run_id, &e).await;
                    None
                }
            };
        }
    }

    async fn continue_after(&self, run_id: &str, step: &Step, stage: &Stage) -> Option<Step> {
        match self.after_success(run_id, step, stage).await {
            Ok(next) => next,
            Err(e) => {
                self.fail_run(run_id, &e).await;
                None
            }
        }
    }

    /// Record and execute one stage.
    async fn run_step(
        &self,
        run_id: &str,
        step: &Step,
        cancel: &CancellationToken,
    ) -> Result<Stage> {
        let mut patch = RunPatch {
            status: Some(step.status()),
            error: Some(None),
            ..Default::default()
        };
        if let Step::Reviewer(n) = step {
            patch.review_pass = Some(*n);
        }
        let run = self.db.update_run(run_id, patch).await?;
        let model = match step.role() {
            Some(role) => {
                let settings = self.db.get_settings().await?;
                let repo = self.db.get_repo(run.repo_id).await?;
                Some(rules::effective_role_model(&settings, &repo, &run, role))
            }
            None => None,
        };
        let iteration = match step {
            Step::Reviewer(n) => *n,
            _ => {
                let kind = step.kind();
                self.db
                    .list_stages(run_id)
                    .await?
                    .iter()
                    .filter(|s| s.kind == kind)
                    .count() as u32
                    + 1
            }
        };
        let stage = self
            .db
            .insert_stage(
                run_id,
                step.kind(),
                iteration,
                model.clone(),
                &step.params(),
            )
            .await?;
        self.touch(run_id).await;

        let ctx = stage::StageCtx::new(
            run_id,
            stage.id,
            self.sink.clone(),
            self.db.clone(),
            self.partials.clone(),
        );
        let result = match step {
            Step::Prepare => self.prepare(&ctx, cancel).await,
            Step::Push => self.push(&ctx, cancel).await,
            _ => {
                self.agent_stage(&ctx, step, model.expect("agent steps have a model"), cancel)
                    .await
            }
        };
        if let Err(e) = &result
            && !e.is::<Cancelled>()
        {
            ctx.log("error", format!("{e:#}"));
        }
        ctx.finish().await;
        let stage = match result {
            Ok(end_sha) => {
                self.db
                    .finish_stage(stage.id, StageStatus::Succeeded, end_sha, None)
                    .await?
            }
            Err(e) => {
                let (status, msg) = if e.is::<Cancelled>() {
                    (StageStatus::Cancelled, "cancelled".to_owned())
                } else {
                    (StageStatus::Failed, format!("{e:#}"))
                };
                if let Err(db_err) = self
                    .db
                    .finish_stage(stage.id, status, None, Some(msg))
                    .await
                {
                    tracing::error!("recording stage {} failure: {db_err:#}", stage.id);
                }
                self.touch(run_id).await;
                return Err(e);
            }
        };
        self.touch(run_id).await;
        Ok(stage)
    }

    /// Transition after a successful stage; `Some(step)` continues in this task.
    async fn after_success(
        &self,
        run_id: &str,
        step: &Step,
        stage: &Stage,
    ) -> Result<Option<Step>> {
        match step {
            Step::Prepare => Ok(Some(Step::Planner(StageParams::default()))),
            Step::Planner(_) => {
                self.wait_for_user(
                    run_id,
                    RunStatus::AwaitingPlanReview,
                    "Plan ready for review",
                    None,
                )
                .await?;
                Ok(None)
            }
            Step::Implementer(_) => self.review_transition(run_id, 0, false, 0).await,
            Step::Reviewer(n) => {
                let findings = self.db.stage_findings(stage.id).await?;
                let validations = self.db.stage_validations(stage.id).await?;
                let clean = findings
                    .iter()
                    .all(|f| f.status == FindingStatus::Dismissed)
                    && validations.iter().all(|v| v.ok);
                let open = findings
                    .iter()
                    .filter(|f| f.status == FindingStatus::Open)
                    .count();
                self.review_transition(run_id, *n, clean, open).await
            }
            Step::PrWriter => {
                self.wait_for_user(
                    run_id,
                    RunStatus::AwaitingPrApproval,
                    "Pull request ready for approval",
                    None,
                )
                .await?;
                Ok(None)
            }
            Step::Push => {
                let run = self
                    .db
                    .update_run(
                        run_id,
                        RunPatch {
                            status: Some(RunStatus::Completed),
                            ..Default::default()
                        },
                    )
                    .await?;
                self.sink.run_updated(&run);
                if let Err(e) = self.remove_workspace(&run).await {
                    tracing::warn!("removing workspace of run {run_id}: {e:#}");
                }
                self.teardown_network(run_id).await;
                self.touch(run_id).await;
                self.sink.notify(
                    "Pull request opened",
                    &format!("{}\n{}", run.title, run.pr_url.unwrap_or_default()),
                );
                Ok(None)
            }
        }
    }

    async fn review_transition(
        &self,
        run_id: &str,
        completed_pass: u32,
        clean: bool,
        open: usize,
    ) -> Result<Option<Step>> {
        let run = self.db.get_run(run_id).await?;
        let settings = self.db.get_settings().await?;
        let repo = self.db.get_repo(run.repo_id).await?;
        let max = rules::effective_max_passes(&settings, &repo, &run);
        match rules::review_next(completed_pass, clean, max) {
            ReviewNext::Pass(n) => Ok(Some(Step::Reviewer(n))),
            ReviewNext::Done { cap_hit } => {
                let note = cap_hit.then(|| {
                    format!("Review stopped after {completed_pass} pass(es) without a clean pass; {open} finding(s) remain open.")
                });
                self.wait_for_user(
                    run_id,
                    RunStatus::AwaitingChangeReview,
                    "Changes ready for review",
                    note,
                )
                .await?;
                Ok(None)
            }
        }
    }

    async fn wait_for_user(
        &self,
        run_id: &str,
        status: RunStatus,
        title: &str,
        note: Option<String>,
    ) -> Result<()> {
        let run = self
            .db
            .update_run(
                run_id,
                RunPatch {
                    status: Some(status),
                    error: Some(None),
                    ..Default::default()
                },
            )
            .await?;
        self.sink.run_updated(&run);
        let body = match note {
            Some(note) => format!("{}\n{note}", run.title),
            None => run.title.clone(),
        };
        self.sink.notify(title, &body);
        Ok(())
    }

    async fn fail_run(&self, run_id: &str, error: &anyhow::Error) {
        let cancelled = error.is::<Cancelled>();
        let msg = if cancelled {
            "cancelled".to_owned()
        } else {
            format!("{error:#}")
        };
        if !cancelled {
            tracing::warn!("run {run_id} failed: {msg}");
        }
        match self
            .db
            .update_run(
                run_id,
                RunPatch {
                    status: Some(RunStatus::Failed),
                    error: Some(Some(msg.clone())),
                    ..Default::default()
                },
            )
            .await
        {
            Ok(run) => {
                self.sink.run_updated(&run);
                if !cancelled {
                    let first = msg.lines().next().unwrap_or_default();
                    self.sink
                        .notify("Run failed", &format!("{}\n{first}", run.title));
                }
            }
            Err(e) => tracing::error!("recording failure of run {run_id}: {e:#}"),
        }
        self.teardown_network(run_id).await;
    }

    /// Emit `run-updated` with the current row (bumping `updated_at`).
    async fn touch(&self, run_id: &str) {
        match self.db.update_run(run_id, RunPatch::default()).await {
            Ok(run) => self.sink.run_updated(&run),
            Err(e) => tracing::warn!("loading run {run_id}: {e:#}"),
        }
    }

    async fn teardown_network(&self, run_id: &str) {
        let Ok(runtime) = self.runtime.get().await else {
            return;
        };
        if let Err(e) = runtime.teardown_run_network(run_id).await {
            tracing::warn!("tearing down network of run {run_id}: {e:#}");
        }
    }
}

pub fn validate_max_passes(n: u32) -> Result<()> {
    if n > 20 {
        bail!("review passes must be between 0 and 20");
    }
    Ok(())
}

fn new_run_id() -> RunId {
    const ALPHABET: [char; 36] = [
        'a', 'b', 'c', 'd', 'e', 'f', 'g', 'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r',
        's', 't', 'u', 'v', 'w', 'x', 'y', 'z', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9',
    ];
    nanoid::nanoid!(8, &ALPHABET)
}
