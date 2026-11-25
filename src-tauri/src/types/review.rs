use serde::{Deserialize, Serialize};

use super::{Id, RunId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Nit,
    Minor,
    Major,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FindingStatus {
    /// Reviewer fixed it in this pass.
    Fixed,
    /// Reviewer decided it does not make sense to act on; `reason` explains.
    Dismissed,
    /// Reviewer could not fix it.
    Open,
}

/// One reviewer finding; written by the reviewer to `findings-pass-<n>.json`.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub id: Id,
    pub run_id: RunId,
    pub stage_id: Id,
    pub pass: u32,
    pub severity: Severity,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub title: String,
    pub description: String,
    pub status: FindingStatus,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ValidationResult {
    pub id: Id,
    pub run_id: RunId,
    pub stage_id: Id,
    pub command: String,
    /// `configured` (repo settings/config.toml) or `agent` (chosen by the agent, reported in summary).
    pub source: String,
    pub exit_code: i64,
    pub ok: bool,
    /// Tail of combined stdout/stderr.
    pub output: String,
    pub created_at: String,
}
