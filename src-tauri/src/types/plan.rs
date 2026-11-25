use serde::{Deserialize, Serialize};

use super::{Id, RunId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanAuthor {
    Planner,
    User,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanVersion {
    pub id: Id,
    pub run_id: RunId,
    pub version: i64,
    pub content: String,
    pub author: PlanAuthor,
    /// Feedback that triggered this version (planner-authored revisions).
    pub feedback: Option<String>,
    pub created_at: String,
}
