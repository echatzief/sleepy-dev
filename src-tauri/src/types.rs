//! Domain and IPC types shared by the backend modules and the Svelte UI.
//! Every type here crosses the Tauri boundary; `src/lib/types.ts` mirrors it.

use serde::{Deserialize, Serialize};

pub type RunId = String;
pub type Id = i64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Planner,
    Implementer,
    Reviewer,
    PrWriter,
}

impl Role {
    pub const ALL: [Role; 4] = [Role::Planner, Role::Implementer, Role::Reviewer, Role::PrWriter];

    pub fn as_str(self) -> &'static str {
        match self {
            Role::Planner => "planner",
            Role::Implementer => "implementer",
            Role::Reviewer => "reviewer",
            Role::PrWriter => "pr_writer",
        }
    }
}

/// Model choice for one role. `model` is a pi model reference `provider/id`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleModel {
    pub model: String,
    /// off | minimal | low | medium | high | xhigh | max
    pub thinking: String,
}

/// Partial per-role overrides (repo or run level). Missing roles inherit.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleModelOverrides {
    pub planner: Option<RoleModel>,
    pub implementer: Option<RoleModel>,
    pub reviewer: Option<RoleModel>,
    pub pr_writer: Option<RoleModel>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RoleModels {
    pub planner: RoleModel,
    pub implementer: RoleModel,
    pub reviewer: RoleModel,
    pub pr_writer: RoleModel,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Resources {
    pub cpus: f64,
    pub memory_mb: u64,
}

/// Global settings (singleton row).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GlobalSettings {
    pub roles: RoleModels,
    /// Max agent/validation containers running at once across all runs.
    pub max_concurrent_containers: u32,
    pub review_max_passes: u32,
    pub resources: Resources,
    /// Pinned `@earendil-works/pi-coding-agent` version baked into agent images.
    pub pi_version: String,
    /// Hosts every run's proxy allows (LLM providers, package registries).
    pub default_allowlist: Vec<String>,
    /// Branch name pattern; placeholders `{id}` and `{slug}`.
    pub branch_pattern: String,
}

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

/// Model entry as reported by pi `get_available_models` (subset).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelInfo {
    pub provider: String,
    pub id: String,
    pub name: String,
    pub reasoning: bool,
    pub context_window: Option<u64>,
    /// USD per million tokens.
    pub cost_input: Option<f64>,
    pub cost_output: Option<f64>,
}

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RepoKind {
    Local,
    Remote,
}

/// Per-repo settings stored in the app (repo files may add to some of them, see `repo_config`).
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileChange {
    Added,
    Modified,
    Deleted,
    Renamed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DiffLineKind {
    Context,
    Add,
    Del,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffLine {
    pub kind: DiffLineKind,
    pub old_no: Option<u32>,
    pub new_no: Option<u32>,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiffHunk {
    pub header: String,
    pub lines: Vec<DiffLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FileDiff {
    pub path: String,
    pub old_path: Option<String>,
    pub change: FileChange,
    pub binary: bool,
    pub hunks: Vec<DiffHunk>,
}

/// Condensed pi event for the live log. Deltas are streamed but never persisted.
///
/// `seq` is unique and increasing across all events (persisted events use it as their DB row id;
/// live-only deltas get their own). Within a stage, events are emitted in `seq` order.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageEvent {
    pub seq: i64,
    pub run_id: RunId,
    pub stage_id: Id,
    pub ts: String,
    #[serde(flatten)]
    pub body: StageEventBody,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", rename_all_fields = "camelCase")]
pub enum StageEventBody {
    /// Streaming assistant text (live only).
    TextDelta { delta: String },
    /// Streaming thinking text (live only).
    ThinkingDelta { delta: String },
    /// Completed assistant text block.
    AssistantText { text: String },
    ToolStart { tool_call_id: String, tool_name: String, args: serde_json::Value },
    ToolEnd { tool_call_id: String, tool_name: String, is_error: bool, duration_ms: Option<u64>, output: String },
    /// Host-side progress (image build, validation, git) and pi stderr.
    Log { level: String, message: String },
    Usage { usage: Usage },
}

impl StageEventBody {
    pub fn is_live_only(&self) -> bool {
        matches!(self, StageEventBody::TextDelta { .. } | StageEventBody::ThinkingDelta { .. })
    }
}

/// Streamed text/thinking of the assistant message in progress (not yet an `assistant_text`),
/// as of event `seq`: it reflects every event of the stage with `seq <= self.seq` and none after.
/// Empty when the stage is not running.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StagePartial {
    pub seq: i64,
    pub text: String,
    pub thinking: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DockerStatus {
    pub available: bool,
    pub version: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PruneReport {
    pub images_removed: u32,
    pub bytes_reclaimed: u64,
}

/// Tauri event names emitted to the UI.
pub mod events {
    /// Payload: `Run`.
    pub const RUN_UPDATED: &str = "run-updated";
    /// Payload: `StageEvent`.
    pub const STAGE_EVENT: &str = "stage-event";
}
