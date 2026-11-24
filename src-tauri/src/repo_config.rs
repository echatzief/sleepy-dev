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
    let path = workspace.join(DIR).join("prompts").join(format!("{}.md", role.as_str()));
    match std::fs::read_to_string(&path) {
        Ok(text) if text.trim().is_empty() => Ok(None),
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_full_config() {
        let cfg = parse(
            r#"
            unknown_top = 1
            [validation]
            commands = ["cargo test", "  ", " cargo clippy -- -D warnings "]
            extra = true
            [network]
            allow = ["proxy.golang.org", ""]
            [other]
            x = "y"
            "#,
        )
        .unwrap();
        assert_eq!(cfg.validation_commands, vec!["cargo test", "cargo clippy -- -D warnings"]);
        assert_eq!(cfg.network_allow, vec!["proxy.golang.org"]);
    }

    #[test]
    fn partial_and_empty_config() {
        assert_eq!(parse("").unwrap(), RepoConfig::default());
        let cfg = parse("[network]\nallow = [\"a.example\"]").unwrap();
        assert!(cfg.validation_commands.is_empty());
        assert_eq!(cfg.network_allow, vec!["a.example"]);
    }

    #[test]
    fn invalid_config_errors() {
        assert!(parse("[validation]\ncommands = \"not a list\"").is_err());
        assert!(parse("[[[").is_err());
    }

    #[test]
    fn load_and_prompt_override_from_disk() {
        let dir = std::env::temp_dir().join(format!("jd-repo-config-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(load(&dir).unwrap(), RepoConfig::default());
        assert_eq!(prompt_override(&dir, Role::Planner).unwrap(), None);

        std::fs::create_dir_all(dir.join(DIR).join("prompts")).unwrap();
        std::fs::write(dir.join(DIR).join("config.toml"), "[validation]\ncommands=[\"make\"]").unwrap();
        std::fs::write(dir.join(DIR).join("prompts/pr_writer.md"), "Write PRs.").unwrap();
        std::fs::write(dir.join(DIR).join("prompts/reviewer.md"), " \n").unwrap();
        assert_eq!(load(&dir).unwrap().validation_commands, vec!["make"]);
        assert_eq!(prompt_override(&dir, Role::PrWriter).unwrap().as_deref(), Some("Write PRs."));
        assert_eq!(prompt_override(&dir, Role::Reviewer).unwrap(), None);

        std::fs::write(dir.join(DIR).join("config.toml"), "nope = [").unwrap();
        let err = format!("{:#}", load(&dir).unwrap_err());
        assert!(err.contains("config.toml"), "{err}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
