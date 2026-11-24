//! Repo-committed configuration under `.jobless-developer/` in the run workspace:
//! - `config.toml`:
//!   ```toml
//!   [validation]
//!   commands = ["cargo test", "cargo clippy -- -D warnings"]
//!   [network]
//!   allow = ["proxy.golang.org"]
//!   ```
//! - `prompts/<role>.md` (`planner`, `implementer`, `reviewer`, `pr_writer`): overrides the stored
//!   global/repo system prompt for that role (a per-run override still wins).

use std::path::Path;

use anyhow::Result;

use crate::types::Role;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoConfig {
    pub validation_commands: Vec<String>,
    pub network_allow: Vec<String>,
}

/// Missing file → default. Invalid TOML → error naming the file.
pub fn load(workspace: &Path) -> Result<RepoConfig> {
    todo!()
}

/// Contents of `.jobless-developer/prompts/<role>.md`, if present and non-empty.
pub fn prompt_override(workspace: &Path, role: Role) -> Result<Option<String>> {
    todo!()
}
