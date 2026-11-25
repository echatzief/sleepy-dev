//! Parsing and validation of the files agents write under `/jobless-developer/run`
//! (host: `runs/<id>/artifacts`). Every parser returns either the typed value or a list of
//! human-readable problems that are sent back to the agent in a single fix-up prompt.

use std::path::Path;

use serde_json::Value;

use crate::db::NewFinding;
use crate::types::{FindingStatus, Severity};

pub type Problems = Vec<String>;

/// A command the agent reports having run (`validation-commands.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReportedCommand {
    pub command: String,
    pub exit_code: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrArtifact {
    pub title: String,
    pub body: String,
}

/// Max artifact size read from disk.
const MAX_ARTIFACT_BYTES: u64 = 2 * 1024 * 1024;

/// Read `name` from `dir`; missing, oversized or non-UTF-8 files are problems.
pub fn read(dir: &Path, name: &str) -> Result<String, Problems> {
    let path = dir.join(name);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(m) => m,
        Err(_) => return Err(vec![format!("`{name}` was not written")]),
    };
    if !meta.is_file() {
        return Err(vec![format!("`{name}` is not a regular file")]);
    }
    if meta.len() > MAX_ARTIFACT_BYTES {
        return Err(vec![format!(
            "`{name}` is larger than {} bytes",
            MAX_ARTIFACT_BYTES
        )]);
    }
    match std::fs::read(&path) {
        Ok(bytes) => {
            String::from_utf8(bytes).map_err(|_| vec![format!("`{name}` is not valid UTF-8")])
        }
        Err(e) => Err(vec![format!("`{name}` could not be read: {e}")]),
    }
}

/// Non-empty Markdown file.
pub fn markdown(dir: &Path, name: &str) -> Result<String, Problems> {
    let text = read(dir, name)?;
    if text.trim().is_empty() {
        return Err(vec![format!("`{name}` is empty")]);
    }
    Ok(text)
}

fn parse_json(name: &str, text: &str) -> Result<Value, Problems> {
    serde_json::from_str(text).map_err(|e| vec![format!("`{name}` is not valid JSON: {e}")])
}

/// `{"findings": [{severity, file, line, title, description, status, reason}]}`.
pub fn parse_findings(name: &str, text: &str) -> Result<Vec<NewFinding>, Problems> {
    let root = parse_json(name, text)?;
    let Some(items) = root.get("findings").and_then(Value::as_array) else {
        return Err(vec![format!(
            "`{name}` must be an object with a `findings` array"
        )]);
    };
    let mut problems = Vec::new();
    let mut findings = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let at = format!("`{name}` findings[{i}]");
        let Some(obj) = item.as_object() else {
            problems.push(format!("{at} is not an object"));
            continue;
        };
        let text_field = |key: &str| {
            obj.get(key)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
        };
        let severity = match text_field("severity")
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("critical") => Some(Severity::Critical),
            Some("major") => Some(Severity::Major),
            Some("minor") => Some(Severity::Minor),
            Some("nit") => Some(Severity::Nit),
            _ => {
                problems.push(format!(
                    "{at}.severity must be one of critical, major, minor, nit"
                ));
                None
            }
        };
        let status = match text_field("status").map(str::to_ascii_lowercase).as_deref() {
            Some("fixed") => Some(FindingStatus::Fixed),
            Some("dismissed") => Some(FindingStatus::Dismissed),
            Some("open") => Some(FindingStatus::Open),
            _ => {
                problems.push(format!("{at}.status must be one of fixed, dismissed, open"));
                None
            }
        };
        let title = text_field("title");
        if title.is_none() {
            problems.push(format!("{at}.title must be a non-empty string"));
        }
        let description = text_field("description");
        if description.is_none() {
            problems.push(format!("{at}.description must be a non-empty string"));
        }
        let file = match obj.get("file") {
            None | Some(Value::Null) => None,
            Some(Value::String(s)) => Some(
                s.trim()
                    .trim_start_matches("./")
                    .trim_start_matches("/workspace/")
                    .to_owned(),
            )
            .filter(|s| !s.is_empty()),
            Some(_) => {
                problems.push(format!("{at}.file must be a string or null"));
                None
            }
        };
        let line = match obj.get("line") {
            None | Some(Value::Null) => None,
            Some(v) => match v.as_u64() {
                Some(n) if n <= u64::from(u32::MAX) => Some(n as u32).filter(|n| *n > 0),
                _ => {
                    problems.push(format!("{at}.line must be a positive integer or null"));
                    None
                }
            },
        };
        let reason = text_field("reason").map(str::to_owned);
        if matches!(status, Some(FindingStatus::Dismissed | FindingStatus::Open))
            && reason.is_none()
        {
            problems.push(format!(
                "{at}.reason is required for dismissed and open findings"
            ));
        }
        if let (Some(severity), Some(status), Some(title), Some(description)) =
            (severity, status, title, description)
        {
            findings.push(NewFinding {
                severity,
                file,
                line,
                title: title.to_owned(),
                description: description.to_owned(),
                status,
                reason,
            });
        }
    }
    if problems.is_empty() {
        Ok(findings)
    } else {
        Err(problems)
    }
}

/// `{"title": "...", "body": "..."}`.
pub fn parse_pr(name: &str, text: &str) -> Result<PrArtifact, Problems> {
    let root = parse_json(name, text)?;
    let mut problems = Vec::new();
    let title = root
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if title.is_empty() {
        problems.push(format!("`{name}` needs a non-empty string `title`"));
    } else if title.contains('\n') {
        problems.push(format!("`{name}` title must be a single line"));
    } else if title.chars().count() > 255 {
        problems.push(format!("`{name}` title must be at most 255 characters"));
    }
    let body = root
        .get("body")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or_default();
    if body.is_empty() {
        problems.push(format!(
            "`{name}` needs a non-empty string `body` (Markdown)"
        ));
    }
    if problems.is_empty() {
        Ok(PrArtifact {
            title: title.to_owned(),
            body: body.to_owned(),
        })
    } else {
        Err(problems)
    }
}

/// `[{"command": "...", "exitCode": 0}]`.
pub fn parse_validation_commands(name: &str, text: &str) -> Result<Vec<ReportedCommand>, Problems> {
    let root = parse_json(name, text)?;
    let Some(items) = root.as_array() else {
        return Err(vec![format!("`{name}` must be a JSON array")]);
    };
    let mut problems = Vec::new();
    let mut commands = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let command = item
            .get("command")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty());
        let exit_code = item.get("exitCode").and_then(Value::as_i64);
        match (command, exit_code) {
            (Some(command), Some(exit_code)) => commands.push(ReportedCommand {
                command: command.to_owned(),
                exit_code,
            }),
            _ => problems.push(format!(
                "`{name}`[{i}] must be {{\"command\": <non-empty string>, \"exitCode\": <integer>}}"
            )),
        }
    }
    if problems.is_empty() {
        Ok(commands)
    } else {
        Err(problems)
    }
}
