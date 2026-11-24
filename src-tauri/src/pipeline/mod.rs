//! Run orchestration.
//!
//! ```text
//! create_run → Prepare (workspace, image, network) → Planner ─▶ AwaitingPlanReview
//!   plan_feedback ─▶ Planner (new plan version)        edit_plan ─▶ user plan version
//!   approve_plan  ─▶ Implementer → validation → Reviewer pass 1..N (fresh container each)
//!                    pass is clean when it reports no `fixed`/`open` findings and validation passes;
//!                    stop at first clean pass or at the pass cap ─▶ AwaitingChangeReview
//!   reject_changes(implementer) ─▶ Implementer(feedback) → review loop (pass counter resets)
//!   reject_changes(planner)     ─▶ Planner(feedback, diff, old plan) ─▶ AwaitingPlanReview
//!   approve_changes ─▶ PrWriter ─▶ AwaitingPrApproval ─approve_pr▶ Push + create PR ─▶ Completed
//! ```
//!
//! - Every agent stage starts from a known commit (`stage.start_sha`) and the host commits the
//!   stage's changes on success (`stage.end_sha`). Retry = reset to `start_sha` and re-run.
//! - Agent and validation containers share a global semaphore (`max_concurrent_containers`).
//! - Validation: configured commands (repo settings + `.jobless-developer/config.toml`) run via
//!   `exec` in the stage's container after pi settles; if none are configured, the implementer /
//!   reviewer report the commands they ran in their summary and those results are recorded.
//! - Usage per stage from pi `get_session_stats`; macOS notification when a run needs review.

pub struct Orchestrator {
    // Implementation-defined.
}
