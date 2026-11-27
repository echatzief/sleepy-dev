use tauri::State;

use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

#[tauri::command]
pub async fn update_pr(
    state: State<'_, AppState>,
    run_id: RunId,
    title: String,
    body: String,
    draft: bool,
) -> CmdResult<Run> {
    state
        .orchestrator
        .update_pr(&run_id, title, body, draft)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn approve_pr(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.approve_pr(&run_id).await.map_err(err)
}
