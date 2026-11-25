use serde::{Deserialize, Serialize};

use super::{Id, Resources, RoleModelOverrides};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepoKind {
    Local,
    Remote,
}

/// Per-repo settings stored in the app (repo files may add to some of them, see `config::repo`).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoSettings {
    pub roles: RoleModelOverrides,
    pub branch_pattern: Option<String>,
    pub validation_commands: Vec<String>,
    /// Added to the global allowlist.
    pub allowlist: Vec<String>,
    pub resources: Option<Resources>,
    pub review_max_passes: Option<u32>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Repo {
    pub id: Id,
    pub name: String,
    pub kind: RepoKind,
    /// Local git checkout (kind = local).
    pub local_path: Option<String>,
    /// Remote URL. For local repos: the remote PRs go to (usually `origin`).
    pub remote_url: Option<String>,
    pub host_account_id: Option<Id>,
    pub default_branch: String,
    pub settings: RepoSettings,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AddRepoInput {
    pub kind: RepoKind,
    pub local_path: Option<String>,
    pub remote_url: Option<String>,
    pub host_account_id: Option<Id>,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BranchList {
    pub default_branch: String,
    pub branches: Vec<String>,
}
