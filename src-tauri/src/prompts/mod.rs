//! Built-in system prompts and per-stage task messages.
//!
//! System prompt resolution for a role (first match wins):
//! 1. run override (`RunOverrides.prompts`)
//! 2. repo file `.jobless-developer/prompts/<role>.md` (base branch content: the pipeline snapshots
//!    `.jobless-developer/` from the fresh workspace at Prepare, so agents cannot change it mid-run)
//! 3. latest repo-scoped stored version
//! 4. latest global stored version
//! 5. built-in default (`prompts/defaults/<role>.md`)
//!
//! The output contract (artifact file names and JSON shapes under `/jobless-developer/run`) is
//! appended by the host to the task message, never to the editable system prompt, so editing a
//! system prompt cannot break the pipeline. See `tasks` for the message builders.

pub mod tasks;

use crate::types::{Role, RunPromptOverrides};

const PLANNER: &str = include_str!("defaults/planner.md");
const IMPLEMENTER: &str = include_str!("defaults/implementer.md");
const REVIEWER: &str = include_str!("defaults/reviewer.md");
const PR_WRITER: &str = include_str!("defaults/pr_writer.md");

/// Built-in default system prompt.
pub fn default_prompt(role: Role) -> &'static str {
    match role {
        Role::Planner => PLANNER,
        Role::Implementer => IMPLEMENTER,
        Role::Reviewer => REVIEWER,
        Role::PrWriter => PR_WRITER,
    }
}

/// Per-run prompt override for a role.
pub fn run_override(overrides: &RunPromptOverrides, role: Role) -> Option<&str> {
    match role {
        Role::Planner => overrides.planner.as_deref(),
        Role::Implementer => overrides.implementer.as_deref(),
        Role::Reviewer => overrides.reviewer.as_deref(),
        Role::PrWriter => overrides.pr_writer.as_deref(),
    }
}

/// Candidate system prompts for one role, in the order of the module docs.
#[derive(Debug, Clone, Default)]
pub struct PromptSources {
    pub run_override: Option<String>,
    pub repo_file: Option<String>,
    pub repo_stored: Option<String>,
    pub global_stored: Option<String>,
}

/// First non-blank source, else the built-in default.
pub fn resolve_system_prompt(role: Role, sources: PromptSources) -> String {
    [
        sources.run_override,
        sources.repo_file,
        sources.repo_stored,
        sources.global_stored,
    ]
    .into_iter()
    .flatten()
    .find(|p| !p.trim().is_empty())
    .unwrap_or_else(|| default_prompt(role).to_owned())
}
