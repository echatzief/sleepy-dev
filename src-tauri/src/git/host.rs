use std::sync::LazyLock;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use reqwest::{Method, RequestBuilder, StatusCode, Url};
use serde_json::{Value, json};

use crate::git::{RemoteScheme, parse_remote_url};
use crate::types::{HostAccount, HostKind};

const USER_AGENT: &str = "sleepy-dev";

static CLIENT: LazyLock<reqwest::Client> = LazyLock::new(|| {
    reqwest::Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(15))
        .timeout(Duration::from_secs(60))
        .build()
        .expect("building HTTP client")
});

pub fn default_api_url(kind: HostKind, base_url: &str) -> String {
    let base = base_url.trim().trim_end_matches('/');
    match kind {
        HostKind::Github => {
            let is_cloud = parse_remote_url(base)
                .is_some_and(|u| matches!(u.host.as_str(), "github.com" | "www.github.com"));
            if is_cloud {
                "https://api.github.com".to_string()
            } else {
                format!("{base}/api/v3")
            }
        }
        HostKind::Gitlab => format!("{base}/api/v4"),
        // Azure accounts are org-scoped; the base URL already carries the org
        // (https://dev.azure.com/{org}) and every endpoint is a suffix of it.
        HostKind::Azure => base.to_string(),
    }
}

pub async fn verify(kind: HostKind, api_url: &str, token: &str) -> Result<String> {
    if kind == HostKind::Azure {
        return verify_azure(api_url, token).await;
    }
    let url = api(api_url, "/user")?;
    let user = send(kind, token, Method::GET, url, None)
        .await
        .context("verifying token")?
        .map_err(|e| e.into_error("verifying token"))?;
    let field = match kind {
        HostKind::Github => "login",
        HostKind::Gitlab => "username",
        HostKind::Azure => unreachable!("handled above"),
    };
    user.get(field)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| anyhow!("verifying token: response from {api_url}/user has no `{field}`"))
}

/// Azure has no `/user`; `connectionData` is org-scoped, so it both validates
/// the token and confirms it can see the account's org.
async fn verify_azure(api_url: &str, token: &str) -> Result<String> {
    let mut url = api(api_url, "/_apis/connectionData")?;
    url.query_pairs_mut()
        .append_pair("api-version", "7.1-preview");
    let data = send(HostKind::Azure, token, Method::GET, url, None)
        .await
        .context("verifying token")?
        .map_err(|e| e.into_error("verifying token"))?;
    let user = data.get("authenticatedUser");
    let name = user
        .and_then(|u| u.get("providerDisplayName"))
        .and_then(Value::as_str)
        .or_else(|| {
            user.and_then(|u| u.get("customDisplayName"))
                .and_then(Value::as_str)
        });
    name.map(str::to_string).ok_or_else(|| {
        anyhow!("verifying token: connectionData from {api_url} has no authenticated user")
    })
}

pub fn repo_path_from_url(remote_url: &str) -> Result<String> {
    let parsed = parse_remote_url(remote_url)
        .ok_or_else(|| anyhow!("unsupported remote URL: {remote_url}"))?;
    if !parsed.path.contains('/') {
        bail!("remote URL {remote_url} does not contain an owner/repository path");
    }
    Ok(parsed.path)
}

pub fn matches_account(account: &HostAccount, remote_url: &str) -> bool {
    let (Some(base), Some(remote)) = (
        parse_remote_url(&account.base_url),
        parse_remote_url(remote_url),
    ) else {
        return false;
    };
    let host_ok = match remote.scheme {
        RemoteScheme::Http | RemoteScheme::Https => {
            remote.host == base.host && remote.effective_web_port() == base.effective_web_port()
        }
        // SSH ports differ from web ports; GitHub also serves SSH on `ssh.github.com`.
        RemoteScheme::Ssh | RemoteScheme::Git => {
            remote.host == base.host || remote.host.strip_prefix("ssh.") == Some(base.host.as_str())
        }
    };
    if !host_ok {
        return false;
    }
    // All Azure orgs share host `dev.azure.com`, so the host match alone would
    // bind the wrong org's token; require the org segment to match too.
    if account.kind == HostKind::Azure {
        return match (azure_org(&base), azure_org(&remote)) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(&b),
            _ => false,
        };
    }
    true
}

/// First path segment of an Azure URL: the org. HTTPS puts it first
/// (`{org}/...`); SSH prefixes it with `v3` (`v3/{org}/...`).
fn azure_org(u: &crate::git::RemoteUrl) -> Option<String> {
    let mut segs = u.path.split('/').filter(|s| !s.is_empty());
    let first = segs.next()?;
    if matches!(u.scheme, RemoteScheme::Ssh | RemoteScheme::Git) && first == "v3" {
        segs.next().map(str::to_string)
    } else {
        Some(first.to_string())
    }
}

pub fn git_username(kind: HostKind) -> &'static str {
    match kind {
        HostKind::Github => "x-access-token",
        HostKind::Gitlab => "oauth2",
        // Azure PATs authenticate via HTTP Basic with an empty username and the
        // PAT as the password, i.e. `base64(":{pat}")`.
        HostKind::Azure => "",
    }
}

#[allow(clippy::too_many_arguments)]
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
    match account.kind {
        HostKind::Github => {
            let repo = account_repo_path(account, remote_url)?;
            github_pull_request(account, token, &repo, head, base, title, body, draft).await
        }
        HostKind::Gitlab => {
            let repo = account_repo_path(account, remote_url)?;
            gitlab_merge_request(account, token, &repo, head, base, title, body, draft).await
        }
        HostKind::Azure => {
            azure_pull_request(account, token, remote_url, head, base, title, body, draft).await
        }
    }
}

/// Azure DevOps repository coordinates. Azure's API needs org, project and repo
/// as separate components, unlike the flat `owner/repo` of GitHub/GitLab.
struct AzureRepo {
    project: String,
    repo: String,
}

/// Extracts `{project, repo}` from an Azure remote URL. Handles HTTPS
/// (`dev.azure.com/{org}/{project}/_git/{repo}`) and SSH
/// (`ssh.dev.azure.com:v3/{org}/{project}/{repo}`). The org is carried by the
/// account's `base_url`/`api_url`, so it is not returned here.
fn parse_azure_repo(remote_url: &str) -> Result<AzureRepo> {
    let parsed = parse_remote_url(remote_url)
        .ok_or_else(|| anyhow!("unsupported remote URL: {remote_url}"))?;
    let segs: Vec<&str> = parsed.path.split('/').filter(|s| !s.is_empty()).collect();
    let coords = match parsed.scheme {
        // SSH: v3/{org}/{project}/{repo}
        RemoteScheme::Ssh | RemoteScheme::Git => match segs.as_slice() {
            ["v3", _org, project, repo] => Some((project.to_string(), repo.to_string())),
            _ => None,
        },
        // HTTPS: {org}/{project}/_git/{repo}
        RemoteScheme::Http | RemoteScheme::Https => match segs.as_slice() {
            [_org, project, "_git", repo] => Some((project.to_string(), repo.to_string())),
            _ => None,
        },
    };
    coords
        .map(|(project, repo)| AzureRepo { project, repo })
        .ok_or_else(|| anyhow!("remote URL {remote_url} is not a recognised Azure DevOps repository"))
}

#[allow(clippy::too_many_arguments)]
async fn azure_pull_request(
    account: &HostAccount,
    token: &str,
    remote_url: &str,
    head: &str,
    base: &str,
    title: &str,
    body: &str,
    draft: bool,
) -> Result<String> {
    let kind = HostKind::Azure;
    let r = parse_azure_repo(remote_url)?;
    let what = format!("creating pull request {head} → {base} in {}/{}", r.project, r.repo);
    let endpoint = format!(
        "/{}/_apis/git/repositories/{}/pullrequests",
        encode_component(&r.project),
        encode_component(&r.repo)
    );
    let create_url = {
        let mut u = api(&account.api_url, &endpoint)?;
        u.query_pairs_mut().append_pair("api-version", "7.0");
        u
    };
    let payload = json!({
        "sourceRefName": format!("refs/heads/{head}"),
        "targetRefName": format!("refs/heads/{base}"),
        "title": title,
        "description": body,
        "isDraft": draft,
    });
    match send(kind, token, Method::POST, create_url, Some(payload))
        .await
        .with_context(|| what.clone())?
    {
        Ok(pr) => azure_web_url(account, &r, &pr).with_context(|| what.clone()),
        // An active PR for the same source/target already exists.
        Err(err) if err.status == StatusCode::CONFLICT => {
            let mut list = api(&account.api_url, &endpoint)?;
            list.query_pairs_mut()
                .append_pair("searchCriteria.sourceRefName", &format!("refs/heads/{head}"))
                .append_pair("searchCriteria.targetRefName", &format!("refs/heads/{base}"))
                .append_pair("searchCriteria.status", "active")
                .append_pair("api-version", "7.0");
            match send(kind, token, Method::GET, list, None).await {
                Ok(Ok(value)) => match value.get("value").and_then(Value::as_array) {
                    Some(prs) if !prs.is_empty() => {
                        tracing::info!(project = r.project, repo = r.repo, head, "pull request already exists; reusing it");
                        azure_web_url(account, &r, &prs[0])
                    }
                    _ => Err(err.into_error(&what)),
                },
                _ => Err(err.into_error(&what)),
            }
        }
        Err(err) => Err(err.into_error(&what)),
    }
}

/// Azure's PR response `url` is an API URL; the human-facing page must be
/// constructed from the (deterministic) `pullRequestId`.
fn azure_web_url(account: &HostAccount, r: &AzureRepo, pr: &Value) -> Result<String> {
    let id = pr
        .get("pullRequestId")
        .and_then(Value::as_i64)
        .ok_or_else(|| anyhow!("response has no `pullRequestId`"))?;
    let base = account.base_url.trim_end_matches('/');
    Ok(format!(
        "{base}/{}/_git/{}/pullrequest/{id}",
        encode_component(&r.project),
        encode_component(&r.repo)
    ))
}

fn account_repo_path(account: &HostAccount, remote_url: &str) -> Result<String> {
    let path = repo_path_from_url(remote_url)?;
    let base_path = parse_remote_url(&account.base_url)
        .map(|u| u.path)
        .unwrap_or_default();
    if !base_path.is_empty()
        && let Some(rest) = path.strip_prefix(&format!("{base_path}/"))
        && rest.contains('/')
    {
        return Ok(rest.to_string());
    }
    Ok(path)
}

/// Retries for a freshly pushed branch GitHub can't read yet (2+4+8+16+32 s worst case).
const GITHUB_REF_RETRIES: u32 = 5;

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
    let payload =
        json!({ "title": title, "head": head, "base": base, "body": body, "draft": draft });
    // Right after a push GitHub may not have registered the new branch yet and rejects the PR
    // with 422 "not all refs are readable". That clears within seconds, so retry with backoff.
    let mut attempt = 0;
    let result = loop {
        let r = send(kind, token, Method::POST, url.clone(), Some(payload.clone()))
            .await
            .with_context(|| what.clone())?;
        match r {
            Err(err)
                if err.status == StatusCode::UNPROCESSABLE_ENTITY
                    && err.message.contains("not all refs are readable")
                    && attempt < GITHUB_REF_RETRIES =>
            {
                attempt += 1;
                tracing::info!(repo, head, attempt, "pushed branch not readable yet; retrying");
                tokio::time::sleep(Duration::from_secs(1 << attempt)).await;
            }
            r => break r,
        }
    };
    match result {
        Ok(pr) => web_url(&pr, "html_url").with_context(|| what.clone()),
        Err(err) if err.status == StatusCode::UNPROCESSABLE_ENTITY => {
            let owner = repo.split('/').next().unwrap_or_default();
            let mut list = api(&account.api_url, &format!("/repos/{repo}/pulls"))?;
            list.query_pairs_mut()
                .append_pair("head", &format!("{owner}:{head}"))
                .append_pair("state", "open");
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
    let title = if draft && !is_gitlab_draft_title(title) {
        format!("Draft: {title}")
    } else {
        title.to_string()
    };
    let payload = json!({
        "source_branch": head,
        "target_branch": base,
        "title": title,
        "description": body,
    });
    let url = api(&account.api_url, &endpoint)?;
    match send(kind, token, Method::POST, url, Some(payload))
        .await
        .with_context(|| what.clone())?
    {
        Ok(mr) => web_url(&mr, "web_url").with_context(|| what.clone()),
        Err(err) if err.status == StatusCode::CONFLICT => {
            let mut list = api(&account.api_url, &endpoint)?;
            list.query_pairs_mut()
                .append_pair("source_branch", head)
                .append_pair("state", "opened");
            match send(kind, token, Method::GET, list, None).await {
                Ok(Ok(Value::Array(mrs))) if !mrs.is_empty() => {
                    tracing::info!(repo, head, "merge request already exists; reusing it");
                    let same_target = mrs
                        .iter()
                        .find(|mr| mr.get("target_branch").and_then(Value::as_str) == Some(base));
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
    ["draft:", "[draft]", "(draft)"]
        .iter()
        .any(|p| lower.starts_with(p))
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
        anyhow!(
            "{what}: {} {}{hint}: {}",
            self.status,
            self.url,
            self.message
        )
    }
}

fn authorize(req: RequestBuilder, kind: HostKind, token: &str) -> RequestBuilder {
    match kind {
        HostKind::Github => req
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28"),
        HostKind::Gitlab => req
            .header("PRIVATE-TOKEN", token)
            .header("Accept", "application/json"),
        HostKind::Azure => req
            .basic_auth("", Some(token))
            .header("Accept", "application/json"),
    }
}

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
    let resp = req
        .send()
        .await
        .with_context(|| format!("{method} {url}"))?;
    let status = resp.status();
    let text = resp
        .text()
        .await
        .with_context(|| format!("reading response of {method} {url}"))?;
    if !status.is_success() {
        tracing::warn!(%status, %url, "git host API request failed");
        return Ok(Err(ApiError {
            status,
            url,
            message: api_error_message(&text),
        }));
    }
    let value = if text.trim().is_empty() {
        Value::Null
    } else {
        serde_json::from_str(&text).with_context(|| format!("invalid JSON from {method} {url}"))?
    };
    Ok(Ok(value))
}

fn api_error_message(body: &str) -> String {
    let Ok(value) = serde_json::from_str::<Value>(body) else {
        let trimmed = body.trim();
        return if trimmed.is_empty() {
            "(empty response)".to_string()
        } else {
            truncate(trimmed, 500)
        };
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
    if parts.is_empty() {
        truncate(body.trim(), 500)
    } else {
        parts.join("; ")
    }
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
