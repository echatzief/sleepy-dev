//! Host-side git via the `git` CLI. The user's checkout is never modified except for adding/removing
//! the run's worktree entry.

use std::path::{Path, PathBuf};

use anyhow::Result;

use crate::types::{BranchList, FileDiff};

/// Commit identity used for stage commits.
pub const AUTHOR_NAME: &str = "jobless-developer";
pub const AUTHOR_EMAIL: &str = "jobless-developer@localhost";

/// HTTPS credentials for a remote. Never written to disk or git config; passed per command.
#[derive(Debug, Clone)]
pub struct GitAuth {
    pub username: String,
    pub token: String,
}

/// Validate `path` is a git work tree; returns its top-level dir.
pub async fn repo_root(path: &Path) -> Result<PathBuf> {
    todo!()
}

/// URL of `remote` (usually `origin`) in a local repo, if configured.
pub async fn remote_url(repo: &Path, remote: &str) -> Result<Option<String>> {
    todo!()
}

/// Local branches plus the default branch (origin/HEAD, else current branch).
pub async fn branches(repo: &Path) -> Result<BranchList> {
    todo!()
}

/// `git worktree add -b <branch> <workspace> <base_ref>`; returns base commit sha.
pub async fn create_worktree(repo: &Path, workspace: &Path, branch: &str, base_ref: &str) -> Result<String> {
    todo!()
}

/// `git worktree remove --force` + prune. The run branch is kept.
pub async fn remove_worktree(repo: &Path, workspace: &Path) -> Result<()> {
    todo!()
}

/// Clone `url` into `workspace`, check out `base_ref`, create `branch`; returns base commit sha.
pub async fn clone_remote(url: &str, auth: Option<&GitAuth>, workspace: &Path, branch: &str, base_ref: &str) -> Result<String> {
    todo!()
}

/// `git ls-remote --symref` default branch and branch names of a remote URL.
pub async fn remote_branches(url: &str, auth: Option<&GitAuth>) -> Result<BranchList> {
    todo!()
}

/// Git common dir of a worktree (absolute). Equal to `<workspace>/.git` for clones.
pub async fn common_dir(workspace: &Path) -> Result<PathBuf> {
    todo!()
}

pub async fn head_sha(workspace: &Path) -> Result<String> {
    todo!()
}

/// Stage everything and commit as jobless-developer. Returns the new sha, or `None` if clean.
pub async fn commit_all(workspace: &Path, message: &str) -> Result<Option<String>> {
    todo!()
}

/// `reset --hard <sha>` + `clean -fd` (used by stage retry).
pub async fn reset_hard(workspace: &Path, sha: &str) -> Result<()> {
    todo!()
}

/// Structured diff `base_sha..HEAD` including uncommitted changes.
pub async fn diff(workspace: &Path, base_sha: &str) -> Result<Vec<FileDiff>> {
    todo!()
}

/// Plain unified diff text `base_sha..HEAD` (for agent prompts).
pub async fn diff_text(workspace: &Path, base_sha: &str) -> Result<String> {
    todo!()
}

/// Push `branch` to `remote_url` over HTTPS (SSH remote URLs are converted) with `auth`.
pub async fn push(workspace: &Path, remote_url: &str, branch: &str, auth: &GitAuth) -> Result<()> {
    todo!()
}

/// Parse `git diff` unified output into structured file diffs.
pub fn parse_unified_diff(text: &str) -> Vec<FileDiff> {
    todo!()
}
