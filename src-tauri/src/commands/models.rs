use anyhow::{Context, Result};
use tauri::State;

use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

/// Models from pi's registry inside the pi image; cached in the DB unless `refresh`.
#[tauri::command]
pub async fn list_models(state: State<'_, AppState>, refresh: bool) -> CmdResult<Vec<ModelInfo>> {
    state.list_models(refresh).await.map_err(err)
}

impl AppState {
    pub async fn list_models(&self, refresh: bool) -> Result<Vec<ModelInfo>> {
        if !refresh && let Some(models) = self.db.get_models_cache().await? {
            return Ok(models);
        }
        let settings = self.db.get_settings().await?;
        let runtime = self.runtime.get().await?;
        let image = runtime
            .ensure_tool_image(&settings.pi_version)
            .await
            .context("building the pi tool image")?;
        let dir = self
            .data_dir
            .join("tmp")
            .join(format!("models-{}", nanoid::nanoid!(10)));
        let result = async {
            self.pi_auth
                .prepare_stage_dir(&runtime, &image, &dir)
                .await
                .context("preparing pi credentials")?;
            let models = runtime
                .list_models(&image, &dir)
                .await
                .context("listing pi models")?;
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
}
