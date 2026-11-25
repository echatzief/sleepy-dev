use tauri::State;

use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

#[tauri::command]
pub async fn get_diff(state: State<'_, AppState>, run_id: RunId) -> CmdResult<Vec<FileDiff>> {
    state.orchestrator.get_diff(&run_id).await.map_err(err)
}

/// Valid in `AwaitingChangeReview`; starts the PR writer.
#[tauri::command]
pub async fn approve_changes(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state
        .orchestrator
        .approve_changes(&run_id)
        .await
        .map_err(err)
}

/// Valid in `AwaitingChangeReview`; restarts at the planner or implementer.
#[tauri::command]
pub async fn reject_changes(
    state: State<'_, AppState>,
    run_id: RunId,
    input: ChangeFeedbackInput,
) -> CmdResult<()> {
    state
        .orchestrator
        .reject_changes(&run_id, input)
        .await
        .map_err(err)
}
