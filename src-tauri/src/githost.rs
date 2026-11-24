//! GitHub / GitLab REST (cloud and self-hosted).

use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{Method, RequestBuilder, StatusCode, Url};
use serde_json::{Value, json};

use crate::git::{RemoteScheme, parse_remote_url};
use crate::types::{HostAccount, HostKind};

const USER_AGENT: &str = "jobless-developer";

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .build()
        .expect("building HTTP client")
});

/// Default REST base for a host kind + web base URL.
/// github.com → https://api.github.com; GHE → <base>/api/v3; GitLab → <base>/api/v4.
pub fn default_api_url(kind: HostKind, base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    match kind {
        HostKind::Github => {
            let is_cloud = parse_remote_url(base)
                .is_some_and(|u| matches!(u.host.as_str(), "github.com" | "www.github.com"));
            if is_cloud { "https://api.github.com".to_string() } else { format!("{base}/api/v3") }
        }
        HostKind::Gitlab => format!("{base}/api/v4"),
    }
}

/// Verify the token; returns the authenticated username.
pub async fn verify(kind: HostKind, api_url: &str, token: &str) -> Result<String> {
    let url = api(api_url, "/user")?;
    let user = send(kind, token, Method::GET, url, None)
        .await
        .context("verifying token")?
        .map_err(|e| e.into_error("verifying token"))?;
    let field = match kind {
        HostKind::Github => "login",
        HostKind::Gitlab => "username",
    };
    user.get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("verifying token: response from {api_url}/user has no `{field}`"))
}

/// `owner/name` (GitHub) or full namespace path (GitLab) from an HTTPS or SSH remote URL.
pub fn repo_path_from_url(remote_url: &str) -> Result<String> {
    let parsed = parse_remote_url(remote_url).ok_or_else(|| anyhow!("unsupported remote URL: {remote_url}"))?;
    if !parsed.path.contains('/') {
        bail!("remote URL {remote_url} does not contain an owner/repository path");
    }
    Ok(parsed.path)
}

/// Whether `remote_url` belongs to `account`'s host.
pub fn matches_account(account: &HostAccount, remote_url: &str) -> bool {
    let (Some(base), Some(remote)) = (parse_remote_url(&account.base_url), parse_remote_url(remote_url)) else {
        return false;
    };
    match remote.scheme {
        RemoteScheme::Http | RemoteScheme::Https => {
            remote.host == base.host && remote.effective_web_port() == base.effective_web_port()
        }
        // SSH ports differ from web ports; GitHub also serves SSH on `ssh.github.com`.
        RemoteScheme::Ssh | RemoteScheme::Git => {
            remote.host == base.host || remote.host.strip_prefix("ssh.") == Some(base.host.as_str())
        }
    }
}

/// Username to use for HTTPS git auth with a token (`x-access-token` for GitHub, `oauth2` for GitLab).
pub fn git_username(kind: HostKind) -> &'static str {
    match kind {
        HostKind::Github => "x-access-token",
        HostKind::Gitlab => "oauth2",
    }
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
    let repo = account_repo_path(account, remote_url)?;
    match account.kind {
        HostKind::Github => github_pull_request(account, token, &repo, head, base, title, body, draft).await,
        HostKind::Gitlab => gitlab_merge_request(account, token, &repo, head, base, title, body, draft).await,
    }
}

/// Repo path relative to the account's base URL (self-hosted instances may live under a sub-path,
/// which appears in HTTPS remote paths).
fn account_repo_path(account: &HostAccount, remote_url: &str) -> Result<String> {
    let path = repo_path_from_url(remote_url)?;
    let base_path = parse_remote_url(&account.base_url).map(|u| u.path).unwrap_or_default();
    if !base_path.is_empty()
        && let Some(rest) = path.strip_prefix(&format!("{base_path}/"))
        && rest.contains('/')
    {
        return Ok(rest.to_string());
    }
    Ok(path)
}

#[allow(clippy::too_many_arguments)]
async fn github_pull_request(
    account: &HostAccount,
    token: &str,
    repo: &str,
    head: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<String> {
    let kind = HostKind::Github;
    let what = format!("creating pull request {head} → {base} in {repo}");
    let url = api(&account.api_url, &format!("/repos/{repo}/pulls"))?;
    let payload = json!({ "title": title, "head": head, "base": base, "body": body, "draft": draft });
    match send(kind, token, Method::POST, url, Some(payload)).await.with_context(|| what.clone())? {
        Ok(pr) => web_url(&pr, "html_url").with_context(|| what.clone()),
        Err(err) if err.status == StatusCode::UNPROCESSABLE_ENTITY => {
            let owner = repo.split('/').next().unwrap_or_default();
            let mut list = api(&account.api_url, &format!("/repos/{repo}/pulls"))?;
            list.query_pairs_mut().append_pair("head", &format!("{owner}:{head}")).append_pair("state", "open");
            match send(kind, token, Method::GET, list, None).await {
                Ok(Ok(Value::Array(prs))) if !prs.is_empty() => {
                    tracing::info!(repo, head, "pull request already exists; reusing it");
                    web_url(&prs[0], "html_url")
                }
                _ => Err(err.into_error(&what)),
            }
        }
        Err(err) => Err(err.into_error(&what)),
    }
}

#[allow(clippy::too_many_arguments)]
async fn gitlab_merge_request(
    account: &HostAccount,
    token: &str,
    repo: &str,
    head: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<String> {
    let kind = HostKind::Gitlab;
    let what = format!("creating merge request {head} → {base} in {repo}");
    let endpoint = format!("/projects/{}/merge_requests", encode_component(repo));
    let title = if draft && !is_gitlab_draft_title(title) { format!("Draft: {title}") } else { title.to_string() };
    let payload = json!({
        "source_branch": head,
        "target_branch": base,
        "title": title,
        "description": body,
    });
    let url = api(&account.api_url, &endpoint)?;
    match send(kind, token, Method::POST, url, Some(payload)).await.with_context(|| what.clone())? {
        Ok(mr) => web_url(&mr, "web_url").with_context(|| what.clone()),
        Err(err) if err.status == StatusCode::CONFLICT => {
            let mut list = api(&account.api_url, &endpoint)?;
            list.query_pairs_mut().append_pair("source_branch", head).append_pair("state", "opened");
            match send(kind, token, Method::GET, list, None).await {
                Ok(Ok(Value::Array(mrs))) if !mrs.is_empty() => {
                    tracing::info!(repo, head, "merge request already exists; reusing it");
                    let same_target = mrs.iter().find(|mr| mr.get("target_branch").and_then(Value::as_str) == Some(base));
                    web_url(same_target.unwrap_or(&mrs[0]), "web_url")
                }
                _ => Err(err.into_error(&what)),
            }
        }
        Err(err) => Err(err.into_error(&what)),
    }
}

fn is_gitlab_draft_title(title: &str) -> bool {
    let lower = title.trim_start().to_ascii_lowercase();
    ["draft:", "[draft]", "(draft)"].iter().any(|p| lower.starts_with(p))
}

fn web_url(value: &Value, field: &str) -> Result<String> {
    value
        .get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("response has no `{field}`"))
}

fn api(api_url: &str, path: &str) -> Result<Url> {
    let raw = format!("{}{path}", api_url.trim().trim_end_matches('/'));
    Url::parse(&raw).with_context(|| format!("invalid API URL {raw}"))
}

/// Percent-encode everything except RFC 3986 unreserved characters (GitLab project IDs).
fn encode_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Non-success API response.
struct ApiError {
    status: StatusCode,
    url: Url,
    message: String,
}

impl ApiError {
    fn into_error(self, what: &str) -> anyhow::Error {
        let hint = match self.status {
            StatusCode::UNAUTHORIZED => " (token invalid or expired)",
            StatusCode::FORBIDDEN => " (token lacks permission or rate limited)",
            StatusCode::NOT_FOUND => " (not found, or the token cannot see it)",
            _ => "",
        };
        anyhow!("{what}: {} {}{hint}: {}", self.status, self.url, self.message)
    }
}

fn authorize(req: RequestBuilder, kind: HostKind, token: &str) -> RequestBuilder {
    match kind {
        HostKind::Github => req
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28"),
        HostKind::Gitlab => req.header("PRIVATE-TOKEN", token).header("Accept", "application/json"),
    }
}

/// Outer error: transport / invalid JSON. Inner error: non-2xx response.
async fn send(
    kind: HostKind,
    token: &str,
    method: Method,
    url: Url,
    body: Option<Value>,
) -> Result<std::result::Result<Value, ApiError>> {
    let mut req = authorize(CLIENT.request(method.clone(), url.clone()), kind, token);
    if let Some(body) = &body {
        req = req.json(body);
    }
    let resp = req.send().await.with_context(|| format!("{method} {url}"))?;
    let status = resp.status();
    let text = resp.text().await.with_context(|| format!("reading response of {method} {url}"))?;
    if !status.is_success() {
        tracing::warn!(%status, %url, "git host API request failed");
        return Ok(Err(ApiError { status, url, message: api_error_message(&text) }));
    }
    let value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).with_context(|| format!("invalid JSON from {method} {url}"))?
    };
    Ok(Ok(value))
}

/// Human-readable message from a GitHub/GitLab error body.
fn api_error_message(body: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        let trimmed = body.trim();
        return if trimmed.is_empty() { "(empty response)".to_string() } else { truncate(trimmed, 500) };
    };
    let mut parts = Vec::new();
    for key in ["message", "error", "error_description"] {
        if let Some(v) = value.get(key) {
            collect_messages(v, &mut parts);
        }
    }
    // GitHub validation errors: [{resource, field, code, message?}]
    if let Some(Value::Array(errors)) = value.get("errors") {
        for e in errors {
            match e.get("message").and_then(Value::as_str) {
                Some(m) => parts.push(m.to_string()),
                None => collect_messages(e, &mut parts),
            }
        }
    }
    parts.dedup();
    if parts.is_empty() { truncate(body.trim(), 500) } else { parts.join("; ") }
}

fn collect_messages(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|i| collect_messages(i, out)),
        Value::Object(map) => {
            for (k, v) in map {
                let mut inner = Vec::new();
                collect_messages(v, &mut inner);
                if !inner.is_empty() {
                    out.push(format!("{k}: {}", inner.join(", ")));
                }
            }
        }
        Value::Null => {}
        other => out.push(other.to_string()),
    }
}

fn truncate(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => format!("{}…", &s[..i]),
        None => s.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn account(kind: HostKind, base_url: &str) -> HostAccount {
        HostAccount {
            id: 1,
            kind,
            label: "test".into(),
            base_url: base_url.into(),
            api_url: default_api_url(kind, base_url),
            username: "me".into(),
        }
    }

    #[test]
    fn default_api_urls() {
        assert_eq!(default_api_url(HostKind::Github, "https://github.com"), "https://api.github.com");
        assert_eq!(default_api_url(HostKind::Github, "https://github.com/"), "https://api.github.com");
        assert_eq!(default_api_url(HostKind::Github, "https://ghe.corp.example/"), "https://ghe.corp.example/api/v3");
        assert_eq!(default_api_url(HostKind::Gitlab, "https://gitlab.com"), "https://gitlab.com/api/v4");
        assert_eq!(
            default_api_url(HostKind::Gitlab, "https://corp.example:8443/gitlab/"),
            "https://corp.example:8443/gitlab/api/v4"
        );
    }

    #[test]
    fn repo_paths() {
        for url in [
            "https://github.com/owner/repo.git",
            "https://github.com/owner/repo",
            "https://user@github.com/owner/repo.git/",
            "git@github.com:owner/repo.git",
            "ssh://git@github.com/owner/repo.git",
            "ssh://git@github.com:22/owner/repo",
            "git://github.com/owner/repo.git",
        ] {
            assert_eq!(repo_path_from_url(url).unwrap(), "owner/repo", "{url}");
        }
        assert_eq!(repo_path_from_url("git@gitlab.com:group/sub/proj.git").unwrap(), "group/sub/proj");
        assert_eq!(repo_path_from_url("https://gitlab.com/group/sub/proj").unwrap(), "group/sub/proj");
        assert!(repo_path_from_url("https://github.com/owner").is_err());
        assert!(repo_path_from_url("/local/path/repo").is_err());
        assert!(repo_path_from_url("").is_err());
    }

    #[test]
    fn account_matching() {
        let gh = account(HostKind::Github, "https://github.com");
        assert!(matches_account(&gh, "https://github.com/o/r.git"));
        assert!(matches_account(&gh, "https://GitHub.com/o/r"));
        assert!(matches_account(&gh, "git@github.com:o/r.git"));
        assert!(matches_account(&gh, "ssh://git@ssh.github.com:443/o/r.git"));
        assert!(!matches_account(&gh, "https://gitlab.com/o/r.git"));
        assert!(!matches_account(&gh, "https://github.com.evil.example/o/r.git"));
        assert!(!matches_account(&gh, "/some/local/path"));

        let gl = account(HostKind::Gitlab, "https://git.corp.example:8443/");
        assert!(matches_account(&gl, "https://git.corp.example:8443/g/p.git"));
        assert!(!matches_account(&gl, "https://git.corp.example/g/p.git"));
        assert!(matches_account(&gl, "ssh://git@git.corp.example:2222/g/p.git"));
        assert!(matches_account(&gl, "git@git.corp.example:g/p.git"));

        let plain = account(HostKind::Gitlab, "https://gitlab.example.com");
        assert!(matches_account(&plain, "https://gitlab.example.com:443/g/p.git"));
        assert!(!matches_account(&plain, "https://gitlab.example.com:8443/g/p.git"));
    }

    #[test]
    fn sub_path_instances() {
        let gl = account(HostKind::Gitlab, "https://corp.example/gitlab");
        assert_eq!(account_repo_path(&gl, "https://corp.example/gitlab/g/p.git").unwrap(), "g/p");
        assert_eq!(account_repo_path(&gl, "git@corp.example:g/p.git").unwrap(), "g/p");
    }

    #[test]
    fn misc_helpers() {
        assert_eq!(encode_component("group/sub proj.x"), "group%2Fsub%20proj.x");
        assert!(is_gitlab_draft_title("Draft: x"));
        assert!(!is_gitlab_draft_title("Drafting x"));
        assert_eq!(git_username(HostKind::Github), "x-access-token");
        assert_eq!(git_username(HostKind::Gitlab), "oauth2");
        assert_eq!(
            api_error_message(r#"{"message":"Validation Failed","errors":[{"resource":"PullRequest","code":"custom","message":"A pull request already exists for o:b."}]}"#),
            "Validation Failed; A pull request already exists for o:b."
        );
        assert_eq!(api_error_message(r#"{"message":["Another open merge request already exists"]}"#), "Another open merge request already exists");
        assert_eq!(api_error_message(r#"{"message":{"title":["can't be blank"]}}"#), "title: can't be blank");
        assert_eq!(api_error_message(r#"{"error":"invalid_token","error_description":"Token expired"}"#), "invalid_token; Token expired");
        assert_eq!(api_error_message("<html>oops</html>"), "<html>oops</html>");
    }
}
