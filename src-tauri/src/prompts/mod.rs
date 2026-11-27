//! The output contract is appended to the task message, never to the editable system prompt, so
//! editing a system prompt cannot break the pipeline.

pub mod tasks;

use crate::types::{Role, RunPromptOverrides};

const PLANNER: &str = include_str!("defaults/planner.md");
const IMPLEMENTER: &str = include_str!("defaults/implementer.md");
const REVIEWER: &str = include_str!("defaults/reviewer.md");
const PR_WRITER: &str = include_str!("defaults/pr_writer.md");

pub fn default_prompt(role: Role) -> &'static str {
    match role {
        Role::Planner => PLANNER,
        Role::Implementer => IMPLEMENTER,
        Role::Reviewer => REVIEWER,
        Role::PrWriter => PR_WRITER,
    }
}

pub fn run_override(overrides: &RunPromptOverrides, role: Role) -> Option<&str> {
    match role {
        Role::Planner => overrides.planner.as_deref(),
        Role::Implementer => overrides.implementer.as_deref(),
        Role::Reviewer => overrides.reviewer.as_deref(),
        Role::PrWriter => overrides.pr_writer.as_deref(),
    }
}

#[derive(Debug, Clone, Default)]
pub struct PromptSources {
    pub run_override: Option<String>,
    pub repo_file: Option<String>,
    pub repo_stored: Option<String>,
    pub global_stored: Option<String>,
}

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
