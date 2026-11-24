//! GitHub / GitLab REST (cloud and self-hosted).

use anyhow::Result;

use crate::types::{HostAccount, HostKind};

/// Default REST base for a host kind + web base URL.
/// github.com → https://api.github.com; GHE → <base>/api/v3; GitLab → <base>/api/v4.
pub fn default_api_url(kind: HostKind, base_url: &str) -> String {
    todo!()
}

/// Verify the token; returns the authenticated username.
pub async fn verify(kind: HostKind, api_url: &str, token: &str) -> Result<String> {
    todo!()
}

/// `owner/name` (GitHub) or full namespace path (GitLab) from an HTTPS or SSH remote URL.
pub fn repo_path_from_url(remote_url: &str) -> Result<String> {
    todo!()
}

/// Whether `remote_url` belongs to `account`'s host.
pub fn matches_account(account: &HostAccount, remote_url: &str) -> bool {
    todo!()
}

/// Username to use for HTTPS git auth with a token (`x-access-token` for GitHub, `oauth2` for GitLab).
pub fn git_username(kind: HostKind) -> &'static str {
    todo!()
}

/// Open a PR (GitHub) / MR (GitLab). Draft: GitHub `draft: true`, GitLab `Draft: ` title prefix.
/// Returns the web URL.
pub async fn create_pull_request(
    account: &HostAccount,
    token: &str,
    remote_url: &str,
    head: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<String> {
    todo!()
}
