use serde::{Deserialize, Serialize};

use super::{Id, RunId, Usage};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageKind {
    Prepare,
    Planner,
    Implementer,
    Reviewer,
    PrWriter,
    Push,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageStatus {
    Queued,
    Running,
    Succeeded,
    Failed,
    Cancelled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Stage {
    pub id: Id,
    pub run_id: RunId,
    pub kind: StageKind,
    /// Review pass number for reviewer stages; attempt counter otherwise.
    pub iteration: u32,
    pub status: StageStatus,
    pub model: Option<String>,
    pub thinking: Option<String>,
    pub start_sha: Option<String>,
    pub end_sha: Option<String>,
    pub usage: Usage,
    pub error: Option<String>,
    pub started_at: Option<String>,
    pub finished_at: Option<String>,
}
