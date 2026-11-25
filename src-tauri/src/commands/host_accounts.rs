use anyhow::{Result, bail};
use tauri::State;

use crate::config::secrets;
use crate::git;
use crate::git::host as githost;
use crate::pipeline::host_token;
use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

#[tauri::command]
pub async fn list_host_accounts(state: State<'_, AppState>) -> CmdResult<Vec<HostAccount>> {
    state.db.list_host_accounts().await.map_err(err)
}

/// Create/update; verifies the token against the host API before saving.
#[tauri::command]
pub async fn save_host_account(
    state: State<'_, AppState>,
    input: HostAccountInput,
) -> CmdResult<HostAccount> {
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

impl AppState {
    pub async fn save_host_account(&self, input: HostAccountInput) -> Result<HostAccount> {
        let base_url = input.base_url.trim().trim_end_matches('/').to_owned();
        if git::parse_remote_url(&base_url).is_none()
            || !(base_url.starts_with("https://") || base_url.starts_with("http://"))
        {
            bail!("base URL must be an http(s) URL like https://github.com");
        }
        let api_url = input
            .api_url
            .as_deref()
            .map(|u| u.trim().trim_end_matches('/').to_owned())
            .filter(|u| !u.is_empty())
            .unwrap_or_else(|| githost::default_api_url(input.kind, &base_url));
        let label = Some(input.label.trim().to_owned())
            .filter(|l| !l.is_empty())
            .unwrap_or_else(|| base_url.clone());
        let new_token = input
            .token
            .as_deref()
            .map(str::trim)
            .filter(|t| !t.is_empty())
            .map(str::to_owned);
        let token = match (&new_token, input.id) {
            (Some(t), _) => t.clone(),
            (None, Some(id)) => {
                self.db.get_host_account(id).await?;
                host_token(id).await?
            }
            (None, None) => bail!("a token is required"),
        };
        let username = githost::verify(input.kind, &api_url, &token).await?;
        let account = HostAccount {
            id: input.id.unwrap_or(0),
            kind: input.kind,
            label,
            base_url,
            api_url,
            username,
        };
        let saved = self.db.upsert_host_account(account).await?;
        if let Some(token) = new_token {
            let id = saved.id;
            let stored =
                tokio::task::spawn_blocking(move || secrets::set_host_token(id, &token)).await?;
            if let Err(e) = stored {
                if input.id.is_none() {
                    let _ = self.db.delete_host_account(id).await;
                }
                return Err(e);
            }
        }
        Ok(saved)
    }
}
