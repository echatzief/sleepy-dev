use serde::{Deserialize, Serialize};

use super::{Id, Role};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PromptScope {
    Global,
    Repo,
}

/// One saved version of a system prompt. The highest version per (role, scope, repo) is active.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PromptVersion {
    pub id: Id,
    pub role: Role,
    pub scope: PromptScope,
    pub repo_id: Option<Id>,
    pub version: i64,
    pub content: String,
    pub created_at: String,
}
