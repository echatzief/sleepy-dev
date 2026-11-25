use serde::{Deserialize, Serialize};

use super::{Id, RunId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedbackTarget {
    Planner,
    Implementer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffSide {
    Old,
    New,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LineComment {
    pub file: String,
    pub line: u32,
    pub side: DiffSide,
    pub body: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeFeedbackInput {
    pub target: FeedbackTarget,
    pub summary: String,
    pub comments: Vec<LineComment>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChangeFeedback {
    pub id: Id,
    pub run_id: RunId,
    pub round: u32,
    pub target: FeedbackTarget,
    pub summary: String,
    pub comments: Vec<LineComment>,
    pub created_at: String,
}
