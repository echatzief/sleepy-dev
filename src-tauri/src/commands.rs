//! Tauri IPC commands. This file is the UI contract; `src/lib/api.ts` wraps every command.
//! Errors are returned as display strings.

use tauri::State;

use crate::state::AppState;
use crate::types::*;

type CmdResult<T> = Result<T, String>;

// ---- environment -------------------------------------------------------------------------------

#[tauri::command]
pub async fn docker_status(state: State<'_, AppState>) -> CmdResult<DockerStatus> {
    todo!()
}

#[tauri::command]
pub async fn prune_images(state: State<'_, AppState>) -> CmdResult<PruneReport> {
    todo!()
}

// ---- settings, prompts, models -----------------------------------------------------------------

#[tauri::command]
pub async fn get_settings(state: State<'_, AppState>) -> CmdResult<GlobalSettings> {
    todo!()
}

#[tauri::command]
pub async fn save_settings(state: State<'_, AppState>, settings: GlobalSettings) -> CmdResult<GlobalSettings> {
    todo!()
}

/// Built-in default system prompt for a role.
#[tauri::command]
pub async fn default_prompt(role: Role) -> CmdResult<String> {
    todo!()
}

/// All versions for (role, scope, repo), newest first.
#[tauri::command]
pub async fn list_prompt_versions(
    state: State<'_, AppState>,
    role: Role,
    scope: PromptScope,
    repo_id: Option<Id>,
) -> CmdResult<Vec<PromptVersion>> {
    todo!()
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
    todo!()
}

/// Models from pi's registry inside the pi image; cached in the DB unless `refresh`.
#[tauri::command]
pub async fn list_models(state: State<'_, AppState>, refresh: bool) -> CmdResult<Vec<ModelInfo>> {
    todo!()
}

// ---- host accounts -----------------------------------------------------------------------------

#[tauri::command]
pub async fn list_host_accounts(state: State<'_, AppState>) -> CmdResult<Vec<HostAccount>> {
    todo!()
}

/// Create/update; verifies the token against the host API before saving.
#[tauri::command]
pub async fn save_host_account(state: State<'_, AppState>, input: HostAccountInput) -> CmdResult<HostAccount> {
    todo!()
}

#[tauri::command]
pub async fn delete_host_account(state: State<'_, AppState>, id: Id) -> CmdResult<()> {
    todo!()
}

// ---- repos -------------------------------------------------------------------------------------

#[tauri::command]
pub async fn list_repos(state: State<'_, AppState>) -> CmdResult<Vec<Repo>> {
    todo!()
}

/// Local: must be a git work tree (else error). Remote: needs a matching host account.
#[tauri::command]
pub async fn add_repo(state: State<'_, AppState>, input: AddRepoInput) -> CmdResult<Repo> {
    todo!()
}

#[tauri::command]
pub async fn update_repo_settings(state: State<'_, AppState>, id: Id, settings: RepoSettings) -> CmdResult<Repo> {
    todo!()
}

#[tauri::command]
pub async fn delete_repo(state: State<'_, AppState>, id: Id) -> CmdResult<()> {
    todo!()
}

#[tauri::command]
pub async fn list_branches(state: State<'_, AppState>, repo_id: Id) -> CmdResult<BranchList> {
    todo!()
}

// ---- runs --------------------------------------------------------------------------------------

/// Creates the run and starts planning in the background.
#[tauri::command]
pub async fn create_run(state: State<'_, AppState>, input: CreateRunInput) -> CmdResult<Run> {
    todo!()
}

/// Newest first.
#[tauri::command]
pub async fn list_runs(state: State<'_, AppState>) -> CmdResult<Vec<Run>> {
    todo!()
}

#[tauri::command]
pub async fn get_run(state: State<'_, AppState>, run_id: RunId) -> CmdResult<RunDetail> {
    todo!()
}

/// Persisted events of a stage (no deltas), oldest first.
#[tauri::command]
pub async fn get_stage_events(state: State<'_, AppState>, stage_id: Id) -> CmdResult<Vec<StageEvent>> {
    todo!()
}

/// Valid in `AwaitingPlanReview`; starts implementing.
#[tauri::command]
pub async fn approve_plan(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    todo!()
}

/// Valid in `AwaitingPlanReview`; stores a user-authored plan version.
#[tauri::command]
pub async fn edit_plan(state: State<'_, AppState>, run_id: RunId, content: String) -> CmdResult<PlanVersion> {
    todo!()
}

/// Valid in `AwaitingPlanReview`; re-runs the planner with feedback.
#[tauri::command]
pub async fn plan_feedback(state: State<'_, AppState>, run_id: RunId, feedback: String) -> CmdResult<()> {
    todo!()
}

#[tauri::command]
pub async fn get_diff(state: State<'_, AppState>, run_id: RunId) -> CmdResult<Vec<FileDiff>> {
    todo!()
}

/// Valid in `AwaitingChangeReview`; starts the PR writer.
#[tauri::command]
pub async fn approve_changes(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    todo!()
}

/// Valid in `AwaitingChangeReview`; restarts at the planner or implementer.
#[tauri::command]
pub async fn reject_changes(state: State<'_, AppState>, run_id: RunId, input: ChangeFeedbackInput) -> CmdResult<()> {
    todo!()
}

/// Valid in `AwaitingPrApproval`.
#[tauri::command]
pub async fn update_pr(state: State<'_, AppState>, run_id: RunId, title: String, body: String, draft: bool) -> CmdResult<Run> {
    todo!()
}

/// Valid in `AwaitingPrApproval`; pushes and opens the PR/MR, then cleans up the workspace.
#[tauri::command]
pub async fn approve_pr(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    todo!()
}

/// Cancels the running stage; the run becomes `Failed` (retryable).
#[tauri::command]
pub async fn cancel_stage(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    todo!()
}

/// Valid in `Failed`; resets the workspace to the failed stage's start sha and re-runs it.
#[tauri::command]
pub async fn retry_stage(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    todo!()
}

/// Cancels anything running; workspace is kept until `delete_run_workspace`.
#[tauri::command]
pub async fn abandon_run(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    todo!()
}

#[tauri::command]
pub async fn delete_run_workspace(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    todo!()
}
