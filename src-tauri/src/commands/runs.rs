use tauri::State;

use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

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

/// Cancels anything running; workspace is kept until `delete_run_workspace`.
#[tauri::command]
pub async fn abandon_run(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.abandon_run(&run_id).await.map_err(err)
}

#[tauri::command]
pub async fn delete_run_workspace(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state
        .orchestrator
        .delete_run_workspace(&run_id)
        .await
        .map_err(err)
}
