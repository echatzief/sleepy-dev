//! Tauri IPC commands. This file is the UI contract; `src/lib/api.ts` wraps every command.
//! Errors are returned as display strings. Logic lives in `impl AppState` below so it can be
//! driven without Tauri.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use tauri::State;

use crate::git::{self, GitAuth};
use crate::githost;
use crate::prompts;
use crate::pipeline::{self, host_token, rules};
use crate::secrets;
use crate::state::AppState;
use crate::types::*;

type CmdResult<T> = Result<T, String>;

fn err(e: anyhow::Error) -> String {
    format!("{e:#}")
}

// ---- environment -------------------------------------------------------------------------------

#[tauri::command]
pub async fn docker_status(state: State<'_, AppState>) -> CmdResult<DockerStatus> {
    Ok(state.runtime.status().await)
}

#[tauri::command]
pub async fn prune_images(state: State<'_, AppState>) -> CmdResult<PruneReport> {
    async { state.runtime.get().await?.prune_images().await }.await.map_err(err)
}

// ---- settings, prompts, models -----------------------------------------------------------------

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<GlobalSettings> {
    state.db.get_settings().await.map_err(err)
}

#[tauri::command]
pub async fn save_settings(state: State<'_, AppState>, settings: GlobalSettings) -> CmdResult<GlobalSettings> {
    state.save_settings(settings).await.map_err(err)
}

/// Built-in default system prompt for a role.
#[tauri::command]
pub async fn default_prompt(role: Role) -> CmdResult<String> {
    Ok(prompts::default_prompt(role).to_owned())
}

/// All versions for (role, scope, repo), newest first.
#[tauri::command]
pub async fn list_prompt_versions(
    state: State<'_, AppState>,
    role: Role,
    scope: PromptScope,
    repo_id: Option<Id>,
) -> CmdResult<Vec<PromptVersion>> {
    async {
        check_prompt_scope(scope, repo_id)?;
        state.db.list_prompt_versions(role, scope, repo_id).await
    }
    .await
    .map_err(err)
}

/// Save a new version (becomes active).
#[tauri::command]
pub async fn save_prompt(
    state: State<'_, AppState>,
    role: Role,
    scope: PromptScope,
    repo_id: Option<Id>,
    content: String,
) -> CmdResult<PromptVersion> {
    state.save_prompt(role, scope, repo_id, content).await.map_err(err)
}

/// Deletes every repo-scoped version of a role's prompt so the repo inherits the global one again.
#[tauri::command]
pub async fn delete_repo_prompts(state: State<'_, AppState>, role: Role, repo_id: Id) -> CmdResult<()> {
    async {
        state.db.get_repo(repo_id).await?;
        state.db.delete_prompts(role, PromptScope::Repo, Some(repo_id)).await?;
        anyhow::Ok(())
    }
    .await
    .map_err(err)
}

/// Models from pi's registry inside the pi image; cached in the DB unless `refresh`.
#[tauri::command]
pub async fn list_models(state: State<'_, AppState>, refresh: bool) -> CmdResult<Vec<ModelInfo>> {
    state.list_models(refresh).await.map_err(err)
}

// ---- host accounts -----------------------------------------------------------------------------

#[tauri::command]
pub async fn list_host_accounts(state: State<'_, AppState>) -> CmdResult<Vec<HostAccount>> {
    state.db.list_host_accounts().await.map_err(err)
}

/// Create/update; verifies the token against the host API before saving.
#[tauri::command]
pub async fn save_host_account(state: State<'_, AppState>, input: HostAccountInput) -> CmdResult<HostAccount> {
    state.save_host_account(input).await.map_err(err)
}

#[tauri::command]
pub async fn delete_host_account(state: State<'_, AppState>, id: Id) -> CmdResult<()> {
    async {
        state.db.get_host_account(id).await?;
        state.db.delete_host_account(id).await?;
        tokio::task::spawn_blocking(move || secrets::delete_host_token(id)).await??;
        anyhow::Ok(())
    }
    .await
    .map_err(err)
}

// ---- repos -------------------------------------------------------------------------------------

#[tauri::command]
pub async fn list_repos(state: State<'_, AppState>) -> CmdResult<Vec<Repo>> {
    state.db.list_repos().await.map_err(err)
}

/// Local: must be a git work tree (else error). Remote: needs a matching host account.
#[tauri::command]
pub async fn add_repo(state: State<'_, AppState>, input: AddRepoInput) -> CmdResult<Repo> {
    state.add_repo(input).await.map_err(err)
}

#[tauri::command]
pub async fn update_repo_settings(state: State<'_, AppState>, id: Id, settings: RepoSettings) -> CmdResult<Repo> {
    state.update_repo_settings(id, settings).await.map_err(err)
}

/// Remote repos need an account matching the remote URL; local repos may have none (a chosen one
/// must match the remote URL when there is one).
#[tauri::command]
pub async fn update_repo_host_account(state: State<'_, AppState>, id: Id, host_account_id: Option<Id>) -> CmdResult<Repo> {
    state.update_repo_host_account(id, host_account_id).await.map_err(err)
}

#[tauri::command]
pub async fn delete_repo(state: State<'_, AppState>, id: Id) -> CmdResult<()> {
    state.delete_repo(id).await.map_err(err)
}

#[tauri::command]
pub async fn list_branches(state: State<'_, AppState>, repo_id: Id) -> CmdResult<BranchList> {
    state.list_branches(repo_id).await.map_err(err)
}

// ---- runs --------------------------------------------------------------------------------------

/// Creates the run and starts planning in the background.
#[tauri::command]
pub async fn create_run(state: State<'_, AppState>, input: CreateRunInput) -> CmdResult<Run> {
    state.orchestrator.create_run(input).await.map_err(err)
}

/// Newest first.
#[tauri::command]
pub async fn list_runs(state: State<'_, AppState>) -> CmdResult<Vec<Run>> {
    state.db.list_runs().await.map_err(err)
}

#[tauri::command]
pub async fn get_run(state: State<'_, AppState>, run_id: RunId) -> CmdResult<RunDetail> {
    state.db.run_detail(&run_id).await.map_err(err)
}

/// Persisted events of a stage (no deltas), oldest first.
#[tauri::command]
pub async fn get_stage_events(state: State<'_, AppState>, stage_id: Id) -> CmdResult<Vec<StageEvent>> {
    state.db.list_events(stage_id).await.map_err(err)
}

/// In-progress assistant text/thinking of a running stage (empty otherwise); see `StagePartial`.
#[tauri::command]
pub async fn get_stage_partial(state: State<'_, AppState>, stage_id: Id) -> CmdResult<StagePartial> {
    Ok(state.orchestrator.stage_partial(stage_id))
}

/// Valid in `AwaitingPlanReview`; starts implementing.
#[tauri::command]
pub async fn approve_plan(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.approve_plan(&run_id).await.map_err(err)
}

/// Valid in `AwaitingPlanReview`; stores a user-authored plan version.
#[tauri::command]
pub async fn edit_plan(state: State<'_, AppState>, run_id: RunId, content: String) -> CmdResult<PlanVersion> {
    state.orchestrator.edit_plan(&run_id, content).await.map_err(err)
}

/// Valid in `AwaitingPlanReview`; re-runs the planner with feedback.
#[tauri::command]
pub async fn plan_feedback(state: State<'_, AppState>, run_id: RunId, feedback: String) -> CmdResult<()> {
    state.orchestrator.plan_feedback(&run_id, feedback).await.map_err(err)
}

#[tauri::command]
pub async fn get_diff(state: State<'_, AppState>, run_id: RunId) -> CmdResult<Vec<FileDiff>> {
    state.orchestrator.get_diff(&run_id).await.map_err(err)
}

/// Valid in `AwaitingChangeReview`; starts the PR writer.
#[tauri::command]
pub async fn approve_changes(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.approve_changes(&run_id).await.map_err(err)
}

/// Valid in `AwaitingChangeReview`; restarts at the planner or implementer.
#[tauri::command]
pub async fn reject_changes(state: State<'_, AppState>, run_id: RunId, input: ChangeFeedbackInput) -> CmdResult<()> {
    state.orchestrator.reject_changes(&run_id, input).await.map_err(err)
}

/// Valid in `AwaitingPrApproval`.
#[tauri::command]
pub async fn update_pr(state: State<'_, AppState>, run_id: RunId, title: String, body: String, draft: bool) -> CmdResult<Run> {
    state.orchestrator.update_pr(&run_id, title, body, draft).await.map_err(err)
}

/// Valid in `AwaitingPrApproval`; pushes and opens the PR/MR, then cleans up the workspace.
#[tauri::command]
pub async fn approve_pr(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.approve_pr(&run_id).await.map_err(err)
}

/// Cancels the running stage; the run becomes `Failed` (retryable).
#[tauri::command]
pub async fn cancel_stage(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.cancel_stage(&run_id).await.map_err(err)
}

/// Valid in `Failed`; resets the workspace to the failed stage's start sha and re-runs it.
#[tauri::command]
pub async fn retry_stage(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.retry_stage(&run_id).await.map_err(err)
}

/// Cancels anything running; workspace is kept until `delete_run_workspace`.
#[tauri::command]
pub async fn abandon_run(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.abandon_run(&run_id).await.map_err(err)
}

#[tauri::command]
pub async fn delete_run_workspace(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.delete_run_workspace(&run_id).await.map_err(err)
}

// ---- logic -------------------------------------------------------------------------------------

fn check_prompt_scope(scope: PromptScope, repo_id: Option<Id>) -> Result<()> {
    match (scope, repo_id) {
        (PromptScope::Global, None) | (PromptScope::Repo, Some(_)) => Ok(()),
        (PromptScope::Global, Some(_)) => bail!("global prompts have no repo"),
        (PromptScope::Repo, None) => bail!("repo prompts need a repo"),
    }
}

fn validate_resources(r: &Resources) -> Result<()> {
    if !(r.cpus > 0.0 && r.cpus <= 256.0) {
        bail!("CPUs must be between 0 and 256");
    }
    if r.memory_mb < 512 {
        bail!("memory must be at least 512 MB");
    }
    Ok(())
}

impl AppState {
    pub async fn save_settings(&self, mut settings: GlobalSettings) -> Result<GlobalSettings> {
        if settings.max_concurrent_containers == 0 || settings.max_concurrent_containers > 64 {
            bail!("max concurrent containers must be between 1 and 64");
        }
        pipeline::validate_max_passes(settings.review_max_passes)?;
        validate_resources(&settings.resources)?;
        settings.pi_version = settings.pi_version.trim().to_owned();
        if settings.pi_version.is_empty() || !settings.pi_version.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c)) {
            bail!("pi version must be a plain version like 1.6.0");
        }
        settings.branch_pattern = settings.branch_pattern.trim().to_owned();
        rules::validate_branch_pattern(&settings.branch_pattern)?;
        for role in [&settings.roles.planner, &settings.roles.implementer, &settings.roles.reviewer, &settings.roles.pr_writer] {
            validate_role_model(role)?;
        }
        settings.default_allowlist = clean_list(settings.default_allowlist);
        self.db.save_settings(&settings).await?;
        self.orchestrator.set_container_capacity(settings.max_concurrent_containers);
        Ok(settings)
    }

    pub async fn save_prompt(&self, role: Role, scope: PromptScope, repo_id: Option<Id>, content: String) -> Result<PromptVersion> {
        check_prompt_scope(scope, repo_id)?;
        if content.trim().is_empty() {
            bail!("the prompt is empty");
        }
        if let Some(id) = repo_id {
            self.db.get_repo(id).await?;
        }
        self.db.save_prompt(role, scope, repo_id, content).await
    }

    pub async fn list_models(&self, refresh: bool) -> Result<Vec<ModelInfo>> {
        if !refresh && let Some(models) = self.db.get_models_cache().await? {
            return Ok(models);
        }
        let settings = self.db.get_settings().await?;
        let runtime = self.runtime.get().await?;
        let image = runtime.ensure_tool_image(&settings.pi_version).await.context("building the pi tool image")?;
        let dir = self.data_dir.join("tmp").join(format!("models-{}", nanoid::nanoid!(10)));
        let result = async {
            self.pi_auth.prepare_stage_dir(&runtime, &image, &dir).await.context("preparing pi credentials")?;
            let models = runtime.list_models(&image, &dir).await.context("listing pi models")?;
            if let Err(e) = self.pi_auth.writeback(&dir).await {
                tracing::warn!("pi credential writeback: {e:#}");
            }
            anyhow::Ok(models)
        }
        .await;
        let _ = tokio::fs::remove_dir_all(&dir).await;
        let mut models = result?;
        models.sort_by(|a, b| (&a.provider, &a.id).cmp(&(&b.provider, &b.id)));
        self.db.save_models_cache(&models).await?;
        Ok(models)
    }

    pub async fn save_host_account(&self, input: HostAccountInput) -> Result<HostAccount> {
        let base_url = input.base_url.trim().trim_end_matches('/').to_owned();
        if git::parse_remote_url(&base_url).is_none() || !(base_url.starts_with("https://") || base_url.starts_with("http://")) {
            bail!("base URL must be an http(s) URL like https://github.com");
        }
        let api_url = input
            .api_url
            .as_deref()
            .map(|u| u.trim().trim_end_matches('/').to_owned())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| githost::default_api_url(input.kind, &base_url));
        let label = Some(input.label.trim().to_owned()).filter(|l| !l.is_empty()).unwrap_or_else(|| base_url.clone());
        let new_token = input.token.as_deref().map(str::trim).filter(|t| !t.is_empty()).map(str::to_owned);
        let token = match (&new_token, input.id) {
            (Some(t), _) => t.clone(),
            (None, Some(id)) => {
                self.db.get_host_account(id).await?;
                host_token(id).await?
            }
            (None, None) => bail!("a token is required"),
        };
        let username = githost::verify(input.kind, &api_url, &token).await?;
        let account = HostAccount { id: input.id.unwrap_or(0), kind: input.kind, label, base_url, api_url, username };
        let saved = self.db.upsert_host_account(account).await?;
        if let Some(token) = new_token {
            let id = saved.id;
            let stored = tokio::task::spawn_blocking(move || secrets::set_host_token(id, &token)).await?;
            if let Err(e) = stored {
                if input.id.is_none() {
                    let _ = self.db.delete_host_account(id).await;
                }
                return Err(e);
            }
        }
        Ok(saved)
    }

    pub async fn add_repo(&self, input: AddRepoInput) -> Result<Repo> {
        let accounts = self.db.list_host_accounts().await?;
        let existing = self.db.list_repos().await?;
        let chosen = match input.host_account_id {
            Some(id) => Some(accounts.iter().find(|a| a.id == id).cloned().with_context(|| format!("host account {id} not found"))?),
            None => None,
        };
        let repo = match input.kind {
            RepoKind::Local => {
                let path = input.local_path.as_deref().map(str::trim).filter(|p| !p.is_empty()).context("pick a local folder")?;
                let root = git::repo_root(Path::new(path)).await?;
                let root = root.canonicalize().unwrap_or(root);
                let root_str = root.to_string_lossy().into_owned();
                if existing.iter().any(|r| r.local_path.as_deref() == Some(root_str.as_str())) {
                    bail!("{root_str} is already added");
                }
                let remote_url = git::remote_url(&root, "origin").await?;
                let account = match (chosen, &remote_url) {
                    (Some(a), _) => Some(a),
                    (None, Some(url)) => accounts.iter().find(|a| githost::matches_account(a, url)).cloned(),
                    (None, None) => None,
                };
                let branches = git::branches(&root).await?;
                Repo {
                    id: 0,
                    name: repo_name(input.name.as_deref(), || root.file_name().map(|n| n.to_string_lossy().into_owned())),
                    kind: RepoKind::Local,
                    local_path: Some(root_str),
                    remote_url,
                    host_account_id: account.map(|a| a.id),
                    default_branch: branches.default_branch,
                    settings: RepoSettings::default(),
                    created_at: String::new(),
                }
            }
            RepoKind::Remote => {
                let url = input.remote_url.as_deref().map(str::trim).filter(|u| !u.is_empty()).context("enter the repository URL")?;
                let parsed = git::parse_remote_url(url).with_context(|| format!("unsupported repository URL: {url}"))?;
                if existing.iter().any(|r| r.kind == RepoKind::Remote && r.remote_url.as_deref() == Some(url)) {
                    bail!("{url} is already added");
                }
                let account = match chosen.or_else(|| accounts.iter().find(|a| githost::matches_account(a, url)).cloned()) {
                    Some(a) => {
                        if !githost::matches_account(&a, url) {
                            bail!("{url} does not belong to host account {} ({})", a.label, a.base_url);
                        }
                        Some(a)
                    }
                    // SSH remotes clone over the user's SSH keys; a host account is only needed to
                    // open PRs and can be added later. HTTP(S) remotes need a token now.
                    None if git::is_ssh_like(url) => None,
                    None => bail!("no host account for {}; add one first", parsed.host),
                };
                let auth = match &account {
                    Some(a) => Some(git_auth(a).await?),
                    None => None,
                };
                let branches = git::remote_branches(url, auth.as_ref()).await?;
                Repo {
                    id: 0,
                    name: repo_name(input.name.as_deref(), || parsed.path.rsplit('/').next().map(str::to_owned)),
                    kind: RepoKind::Remote,
                    local_path: None,
                    remote_url: Some(url.to_owned()),
                    host_account_id: account.map(|a| a.id),
                    default_branch: branches.default_branch,
                    settings: RepoSettings::default(),
                    created_at: String::new(),
                }
            }
        };
        self.db.insert_repo(repo).await
    }

    pub async fn update_repo_settings(&self, id: Id, mut settings: RepoSettings) -> Result<Repo> {
        if let Some(p) = settings.branch_pattern.as_deref().map(str::trim) {
            if p.is_empty() {
                settings.branch_pattern = None;
            } else {
                rules::validate_branch_pattern(p)?;
                settings.branch_pattern = Some(p.to_owned());
            }
        }
        if let Some(n) = settings.review_max_passes {
            pipeline::validate_max_passes(n)?;
        }
        if let Some(r) = &settings.resources {
            validate_resources(r)?;
        }
        for role in [&settings.roles.planner, &settings.roles.implementer, &settings.roles.reviewer, &settings.roles.pr_writer]
            .into_iter()
            .flatten()
        {
            validate_role_model(role)?;
        }
        settings.validation_commands = clean_list(settings.validation_commands);
        settings.allowlist = clean_list(settings.allowlist);
        self.db.update_repo_settings(id, &settings).await
    }

    pub async fn update_repo_host_account(&self, id: Id, host_account_id: Option<Id>) -> Result<Repo> {
        let repo = self.db.get_repo(id).await?;
        let account = match host_account_id {
            Some(account_id) => Some(self.db.get_host_account(account_id).await?),
            None => None,
        };
        match (repo.kind, &account, repo.remote_url.as_deref()) {
            (RepoKind::Remote, None, Some(url)) if !git::is_ssh_like(url) => bail!("this remote repo needs a host account"),
            (RepoKind::Remote, None, None) => bail!("remote repo has no URL"),
            (RepoKind::Remote, Some(_), None) => bail!("remote repo has no URL"),
            (_, Some(a), Some(url)) if !githost::matches_account(a, url) => {
                bail!("{url} does not belong to host account {} ({})", a.label, a.base_url)
            }
            _ => {}
        }
        self.db.update_repo_host_account(id, host_account_id).await
    }

    /// Refuses while any of the repo's runs is in progress; otherwise removes the runs' workspaces,
    /// run dirs and networks, then the repo with its runs and prompts.
    pub async fn delete_repo(&self, id: Id) -> Result<()> {
        self.db.get_repo(id).await?;
        let runs = self.db.runs_for_repo(id).await?;
        if let Some(run) = runs.iter().find(|r| !matches!(r.status, RunStatus::Completed | RunStatus::Failed | RunStatus::Abandoned)) {
            bail!("run \"{}\" is {}; abandon it first", run.title, rules::status_label(run.status));
        }
        for run in &runs {
            self.orchestrator.purge_run_files(run).await?;
        }
        self.db.delete_repo(id).await
    }

    pub async fn list_branches(&self, repo_id: Id) -> Result<BranchList> {
        let repo = self.db.get_repo(repo_id).await?;
        match repo.kind {
            RepoKind::Local => git::branches(&PathBuf::from(repo.local_path.context("local repo has no path")?)).await,
            RepoKind::Remote => {
                let url = repo.remote_url.as_deref().context("remote repo has no URL")?;
                let auth = match repo.host_account_id {
                    Some(id) => Some(git_auth(&self.db.get_host_account(id).await?).await?),
                    None => None,
                };
                git::remote_branches(url, auth.as_ref()).await
            }
        }
    }
}

fn validate_role_model(role: &RoleModel) -> Result<()> {
    let model = role.model.trim();
    if model.split_once('/').is_none_or(|(p, m)| p.is_empty() || m.is_empty()) {
        bail!("model `{model}` must be `provider/id`");
    }
    const LEVELS: [&str; 7] = ["off", "minimal", "low", "medium", "high", "xhigh", "max"];
    if !LEVELS.contains(&role.thinking.as_str()) {
        bail!("thinking level `{}` must be one of {}", role.thinking, LEVELS.join(", "));
    }
    Ok(())
}

fn clean_list(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for item in items {
        let item = item.trim();
        if !item.is_empty() && !out.iter().any(|o| o == item) {
            out.push(item.to_owned());
        }
    }
    out
}

fn repo_name(explicit: Option<&str>, derive: impl FnOnce() -> Option<String>) -> String {
    explicit
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .or_else(derive)
        .map(|n| n.trim_end_matches(".git").to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "repository".to_owned())
}

async fn git_auth(account: &HostAccount) -> Result<GitAuth> {
    Ok(GitAuth { username: githost::git_username(account.kind).to_owned(), token: host_token(account.id).await? })
}
