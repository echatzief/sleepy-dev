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
    Failed,
    Abandoned,
}

/// How the planner classified the change. Drives the `{type}` branch-pattern token.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangeType {
    #[default]
    Feature,
    Bug,
    Tc,
}

impl ChangeType {
    /// The token substituted into `{type}` in a branch pattern.
    pub fn branch_token(self) -> &'static str {
        match self {
            ChangeType::Feature => "feature",
            ChangeType::Bug => "bug",
            ChangeType::Tc => "tc",
        }
    }

    /// Lenient parse of a planner-written type label; `None` when unrecognised.
    pub fn parse(text: &str) -> Option<Self> {
        match text.trim().to_ascii_lowercase().as_str() {
            "feature" | "feat" => Some(Self::Feature),
            "bug" | "fix" => Some(Self::Bug),
            "tc" | "chore" | "refactor" | "tech-core" => Some(Self::Tc),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunOverrides {
    pub roles: RoleModelOverrides,
    pub prompts: RunPromptOverrides,
    pub review_max_passes: Option<u32>,
    #[serde(default)]
    pub stages: RunStages,
    #[serde(default)]
    pub credentials_account_id: Option<Id>,
}

/// Optional pipeline stages of a run. The implementer always runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunStages {
    pub planner: bool,
    pub reviewer: bool,
    pub pull_request: bool,
}

impl Default for RunStages {
    fn default() -> Self {
        Self {
            planner: true,
            reviewer: true,
            pull_request: true,
        }
    }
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
    #[serde(default)]
    pub change_type: ChangeType,
    pub overrides: RunOverrides,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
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
    pub change_type: ChangeType,
    pub workspace_path: Option<String>,
    pub overrides: RunOverrides,
    pub review_pass: u32,
    pub pr_title: Option<String>,
    pub pr_body: Option<String>,
    pub pr_draft: bool,
    pub pr_url: Option<String>,
    pub error: Option<String>,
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_overrides_default_to_all_stages() {
        let o: RunOverrides =
            serde_json::from_str(r#"{"roles":{},"prompts":{},"reviewMaxPasses":null}"#).unwrap();
        assert_eq!(o.stages, RunStages::default());
        assert!(o.stages.planner && o.stages.reviewer && o.stages.pull_request);
    }

    #[test]
    fn stages_round_trip() {
        let s = RunStages {
            planner: false,
            reviewer: true,
            pull_request: false,
        };
        let json = serde_json::to_string(&s).unwrap();
        assert!(json.contains("\"pullRequest\":false"));
        assert_eq!(serde_json::from_str::<RunStages>(&json).unwrap(), s);
    }
}
