use anyhow::{Result, bail};
use tauri::State;

use crate::prompts;
use crate::state::AppState;
use crate::types::*;

use super::{CmdResult, err};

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
    state
        .save_prompt(role, scope, repo_id, content)
        .await
        .map_err(err)
}

/// Deletes every repo-scoped version of a role's prompt so the repo inherits the global one again.
#[tauri::command]
pub async fn delete_repo_prompts(
    state: State<'_, AppState>,
    role: Role,
    repo_id: Id,
) -> CmdResult<()> {
    async {
        state.db.get_repo(repo_id).await?;
        state
            .db
            .delete_prompts(role, PromptScope::Repo, Some(repo_id))
            .await?;
        anyhow::Ok(())
    }
    .await
    .map_err(err)
}

impl AppState {
    pub async fn save_prompt(
        &self,
        role: Role,
        scope: PromptScope,
        repo_id: Option<Id>,
        content: String,
    ) -> Result<PromptVersion> {
        check_prompt_scope(scope, repo_id)?;
        if content.trim().is_empty() {
            bail!("the prompt is empty");
        }
        if let Some(id) = repo_id {
            self.db.get_repo(id).await?;
        }
        self.db.save_prompt(role, scope, repo_id, content).await
    }
}

fn check_prompt_scope(scope: PromptScope, repo_id: Option<Id>) -> Result<()> {
    match (scope, repo_id) {
        (PromptScope::Global, None) | (PromptScope::Repo, Some(_)) => Ok(()),
        (PromptScope::Global, Some(_)) => bail!("global prompts have no repo"),
        (PromptScope::Repo, None) => bail!("repo prompts need a repo"),
    }
}
