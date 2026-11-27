use tauri::State;

use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

#[tauri::command]
pub async fn get_stage_events(
    state: State<'_, AppState>,
    stage_id: Id,
) -> CmdResult<Vec<StageEvent>> {
    state.db.list_events(stage_id).await.map_err(err)
}

#[tauri::command]
pub async fn get_stage_partial(
    state: State<'_, AppState>,
    stage_id: Id,
) -> CmdResult<StagePartial> {
    Ok(state.orchestrator.stage_partial(stage_id))
}

#[tauri::command]
pub async fn cancel_stage(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.cancel_stage(&run_id).await.map_err(err)
}

#[tauri::command]
pub async fn retry_stage(state: State<'_, AppState>, run_id: RunId) -> CmdResult<()> {
    state.orchestrator.retry_stage(&run_id).await.map_err(err)
}
