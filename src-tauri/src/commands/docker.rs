use tauri::State;

use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

#[tauri::command]
pub async fn docker_status(state: State<'_, AppState>) -> CmdResult<DockerStatus> {
    Ok(state.runtime.status().await)
}

#[tauri::command]
pub async fn prune_images(state: State<'_, AppState>) -> CmdResult<PruneReport> {
    async { state.runtime.get().await?.prune_images().await }
        .await
        .map_err(err)
}
