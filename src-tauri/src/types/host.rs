use serde::{Deserialize, Serialize};

use super::Id;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HostKind {
    Github,
    Gitlab,
    Azure,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HostAccount {
    pub id: Id,
    pub kind: HostKind,
    pub label: String,
    pub base_url: String,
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
    pub api_url: Option<String>,
    pub token: Option<String>,
}
