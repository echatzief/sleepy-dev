use serde::{Deserialize, Serialize};

use super::Id;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    Github,
    Gitlab,
}

/// A GitHub/GitLab account (github.com, gitlab.com or self-hosted). Token lives in Keychain.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostAccount {
    pub id: Id,
    pub kind: HostKind,
    pub label: String,
    /// Web base URL, e.g. `https://github.com` or `https://git.corp.example`.
    pub base_url: String,
    /// REST API base, e.g. `https://api.github.com`, `https://ghe.corp/api/v3`, `https://gitlab.com/api/v4`.
    pub api_url: String,
    pub username: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostAccountInput {
    pub id: Option<Id>,
    pub kind: HostKind,
    pub label: String,
    pub base_url: String,
    /// Derived from kind + base_url when absent.
    pub api_url: Option<String>,
    /// Required on create; on update `None` keeps the stored token.
    pub token: Option<String>,
}
