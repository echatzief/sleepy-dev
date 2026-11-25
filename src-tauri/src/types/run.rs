use serde::{Deserialize, Serialize};

use super::{
    ChangeFeedback, Finding, Id, PlanVersion, RoleModelOverrides, RunId, Stage, ValidationResult,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunStatus {
    Planning,
    AwaitingPlanReview,
    Implementing,
    Reviewing,
    AwaitingChangeReview,
    WritingPr,
    AwaitingPrApproval,
    Pushing,
    Completed,
    /// A stage failed or was cancelled; `retry_stage` resumes it.
    Failed,
    Abandoned,
}

/// Per-run overrides chosen on the new-run screen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOverrides {
    pub roles: RoleModelOverrides,
    pub prompts: RunPromptOverrides,
    pub review_max_passes: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunPromptOverrides {
    pub planner: Option<String>,
    pub implementer: Option<String>,
    pub reviewer: Option<String>,
    pub pr_writer: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateRunInput {
    pub repo_id: Id,
    pub prompt: String,
    pub title: Option<String>,
    pub base_branch: String,
    pub overrides: RunOverrides,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    /// USD as reported by pi.
    pub cost: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Run {
    pub id: RunId,
    pub repo_id: Id,
    pub repo_name: String,
    pub title: String,
    pub prompt: String,
    pub status: RunStatus,
    pub base_branch: String,
    pub base_sha: Option<String>,
    pub branch: String,
    pub workspace_path: Option<String>,
    pub overrides: RunOverrides,
    /// 1-based review pass currently running or last run.
    pub review_pass: u32,
    pub pr_title: Option<String>,
    pub pr_body: Option<String>,
    pub pr_draft: bool,
    pub pr_url: Option<String>,
    pub error: Option<String>,
    /// Summed over all stages.
    pub usage: Usage,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunDetail {
    pub run: Run,
    pub stages: Vec<Stage>,
    pub plan_versions: Vec<PlanVersion>,
    pub findings: Vec<Finding>,
    pub validations: Vec<ValidationResult>,
    pub feedback: Vec<ChangeFeedback>,
}
