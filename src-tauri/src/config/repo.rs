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

use std::io::ErrorKind;
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;

use crate::types::Role;

const DIR: &str = ".jobless-developer";

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RepoConfig {
    pub validation_commands: Vec<String>,
    pub network_allow: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawConfig {
    #[serde(default)]
    validation: RawValidation,
    #[serde(default)]
    network: RawNetwork,
}

#[derive(Debug, Default, Deserialize)]
struct RawValidation {
    #[serde(default)]
    commands: Vec<String>,
}

#[derive(Debug, Default, Deserialize)]
struct RawNetwork {
    #[serde(default)]
    allow: Vec<String>,
}

fn clean(items: Vec<String>) -> Vec<String> {
    items
        .into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn parse(text: &str) -> Result<RepoConfig, toml::de::Error> {
    let raw: RawConfig = toml::from_str(text)?;
    Ok(RepoConfig {
        validation_commands: clean(raw.validation.commands),
        network_allow: clean(raw.network.allow),
    })
}

/// Missing file → default. Invalid TOML → error naming the file.
pub fn load(workspace: &Path) -> Result<RepoConfig> {
    let path = workspace.join(DIR).join("config.toml");
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(RepoConfig::default()),
        Err(e) => return Err(e).with_context(|| format!("reading {}", path.display())),
    };
    parse(&text).with_context(|| format!("invalid TOML in {}", path.display()))
}

/// Contents of `.jobless-developer/prompts/<role>.md`, if present and non-empty.
pub fn prompt_override(workspace: &Path, role: Role) -> Result<Option<String>> {
    let path = workspace
        .join(DIR)
        .join("prompts")
        .join(format!("{}.md", role.as_str()));
    match std::fs::read_to_string(&path) {
        Ok(text) if text.trim().is_empty() => Ok(None),
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}
