use tauri::State;

use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

#[tauri::command]
pub async fn approve_plan(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.approve_plan(&run_id).await.map_err(err)
}

#[tauri::command]
pub async fn edit_plan(
    state: State<'_, AppState>,
    run_id: RunId,
    content: String,
) -> CmdResult<PlanVersion> {
    state
        .orchestrator
        .edit_plan(&run_id, content)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn plan_feedback(
    state: State<'_, AppState>,
    run_id: RunId,
    feedback: String,
) -> CmdResult<()> {
    state
        .orchestrator
        .plan_feedback(&run_id, feedback)
        .await
        .map_err(err)
}
