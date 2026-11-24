//! Host-side git via the `git` CLI. The user's checkout is never modified except for adding/removing
//! the run's worktree entry.
//!
//! Every invocation runs with `GIT_TERMINAL_PROMPT=0` and `LC_ALL=C`. Hooks are disabled for the
//! commands that would run them (commit, push): worktree contents are agent-written and must not
//! execute on the host. Tokens are passed as an `http.<origin>.extraHeader` through git's
//! `GIT_CONFIG_COUNT`/`GIT_CONFIG_KEY_n`/`GIT_CONFIG_VALUE_n` environment (the env equivalent of
//! `-c`, which keeps the secret out of the process list and error messages); they never reach
//! URLs or `.git/config`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, anyhow, bail};
use base64::prelude::{BASE64_STANDARD, Engine as _};
use tokio::process::Command;

use crate::types::{BranchList, DiffHunk, DiffLine, DiffLineKind, FileChange, FileDiff};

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
    if !path.is_dir() {
        bail!("{} is not a directory", path.display());
    }
    let out = Git::new(path)
        .args(["rev-parse", "--show-toplevel"])
        .run()
        .await
        .with_context(|| format!("{} is not inside a git work tree", path.display()))?;
    let top = out.trim();
    if top.is_empty() {
        bail!("{} is not inside a git work tree", path.display());
    }
    Ok(PathBuf::from(top))
}

/// URL of `remote` (usually `origin`) in a local repo, if configured.
pub async fn remote_url(repo: &Path, remote: &str) -> Result<Option<String>> {
    let out = Git::new(repo)
        .args(["config", "--get", &format!("remote.{remote}.url")])
        .run_status()
        .await?;
    match out.code {
        Some(0) => Ok(Some(out.stdout.trim().to_string()).filter(|s| !s.is_empty())),
        // 1 = key not set
        Some(1) => Ok(None),
        _ => Err(out.error()),
    }
}

/// Local branches plus the default branch (origin/HEAD, else current branch).
///
/// Default resolution: `refs/remotes/origin/HEAD` → `init.defaultBranch` (if that branch exists
/// locally) → current branch → `main`/`master` (if present) → first branch → `main`.
pub async fn branches(repo: &Path) -> Result<BranchList> {
    let listing = Git::new(repo)
        .args(["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        .run()
        .await
        .context("listing branches")?;
    let mut branches: Vec<String> = listing.lines().map(str::trim).filter(|l| !l.is_empty()).map(String::from).collect();

    let origin_head = Git::new(repo)
        .args(["symbolic-ref", "--quiet", "--short", "refs/remotes/origin/HEAD"])
        .run_status()
        .await?;
    let mut default = origin_head
        .success()
        .then(|| origin_head.stdout.trim().strip_prefix("origin/").map(str::to_string))
        .flatten()
        .filter(|s| !s.is_empty());

    if default.is_none() {
        let init = Git::new(repo).args(["config", "--get", "init.defaultBranch"]).run_status().await?;
        let init = init.stdout.trim();
        if !init.is_empty() && branches.iter().any(|b| b == init) {
            default = Some(init.to_string());
        }
    }
    if default.is_none() {
        let current = Git::new(repo).args(["symbolic-ref", "--quiet", "--short", "HEAD"]).run_status().await?;
        if current.success() && !current.stdout.trim().is_empty() {
            default = Some(current.stdout.trim().to_string());
        }
    }
    let default = default
        .or_else(|| ["main", "master"].into_iter().find(|c| branches.iter().any(|b| b == c)).map(String::from))
        .or_else(|| branches.first().cloned())
        .unwrap_or_else(|| "main".to_string());

    if !branches.contains(&default) {
        branches.insert(0, default.clone());
    }
    Ok(BranchList { default_branch: default, branches })
}

/// `git worktree add -b <branch> <workspace> <base_ref>`; returns base commit sha.
pub async fn create_worktree(repo: &Path, workspace: &Path, branch: &str, base_ref: &str) -> Result<String> {
    let sha = resolve_commit(repo, base_ref).await?;
    ensure_parent(workspace)?;
    Git::new(repo)
        .arg("worktree")
        .arg("add")
        .arg("-b")
        .arg(branch)
        .arg(workspace)
        .arg(&sha)
        .run()
        .await
        .with_context(|| format!("creating worktree {} on branch {branch}", workspace.display()))?;
    tracing::info!(repo = %repo.display(), workspace = %workspace.display(), branch, base = %sha, "created worktree");
    Ok(sha)
}

/// `git worktree remove --force` + prune. The run branch is kept.
pub async fn remove_worktree(repo: &Path, workspace: &Path) -> Result<()> {
    let removed = Git::new(repo).arg("worktree").arg("remove").arg("--force").arg(workspace).run().await;
    if let Err(e) = &removed {
        tracing::warn!(workspace = %workspace.display(), "git worktree remove failed: {e:#}");
    }
    Git::new(repo).args(["worktree", "prune"]).run().await.context("pruning worktrees")?;
    if workspace.exists() {
        let cause = removed.err().map(|e| format!(": {e:#}")).unwrap_or_default();
        bail!("worktree directory {} still exists after removal{cause}", workspace.display());
    }
    Ok(())
}

/// Transport URL for a git network operation and the auth to attach to it.
///
/// SSH (`git@host:…`, `ssh://`) and `git://` remotes use their native transport over the user's
/// SSH keys/agent; the host-account token is for the web API only and is never attached. HTTP(S)
/// remotes use the token via `Authorization: Basic` when one is given, and are otherwise fetched
/// anonymously.
fn transport<'a>(url: &str, auth: Option<&'a GitAuth>) -> (String, Option<&'a GitAuth>) {
    match parse_remote_url(url) {
        Some(u) if matches!(u.scheme, RemoteScheme::Ssh | RemoteScheme::Git) => (url.to_string(), None),
        _ => match auth {
            Some(_) => (https_remote_url(url).unwrap_or_else(|_| url.to_string()), auth),
            None => (url.to_string(), None),
        },
    }
}

/// Whether `url` is an SSH/`git://` remote (cloned over the user's SSH keys rather than a token).
pub fn is_ssh_like(url: &str) -> bool {
    parse_remote_url(url).is_some_and(|u| matches!(u.scheme, RemoteScheme::Ssh | RemoteScheme::Git))
}

/// Clone `url` into `workspace`, check out `base_ref`, create `branch`; returns base commit sha.
///
/// SSH-style URLs clone over SSH (the user's keys); HTTP(S) URLs use `auth`'s token. `origin` is
/// always left pointing at the plain `url` as given.
pub async fn clone_remote(url: &str, auth: Option<&GitAuth>, workspace: &Path, branch: &str, base_ref: &str) -> Result<String> {
    ensure_parent(workspace)?;
    let (fetch_url, auth) = transport(url, auth);
    let cwd = workspace.parent().map(Path::to_path_buf).unwrap_or_else(std::env::temp_dir);
    Git::new(&cwd)
        .auth(&fetch_url, auth)
        .args(["clone", "--no-checkout", "--origin", "origin", "--", &fetch_url])
        .arg(workspace)
        .run()
        .await
        .with_context(|| format!("cloning {url}"))?;
    if fetch_url != url {
        Git::new(workspace).args(["remote", "set-url", "origin", url]).run().await?;
    }
    let sha = resolve_commit(workspace, base_ref).await?;
    Git::new(workspace)
        .args(["checkout", "-q", "--no-track", "-b", branch, &sha])
        .run()
        .await
        .with_context(|| format!("creating branch {branch} at {base_ref}"))?;
    tracing::info!(url, workspace = %workspace.display(), branch, base = %sha, "cloned repository");
    Ok(sha)
}

/// `git ls-remote --symref` default branch and branch names of a remote URL.
pub async fn remote_branches(url: &str, auth: Option<&GitAuth>) -> Result<BranchList> {
    let (fetch_url, auth) = transport(url, auth);
    let out = Git::new(&std::env::temp_dir())
        .auth(&fetch_url, auth)
        .args(["ls-remote", "--symref", "--", &fetch_url, "HEAD", "refs/heads/*"])
        .run()
        .await
        .with_context(|| format!("listing branches of {url}"))?;
    let (default, branches) = parse_ls_remote(&out);
    let default = default
        .or_else(|| ["main", "master"].into_iter().find(|c| branches.iter().any(|b| b == c)).map(String::from))
        .or_else(|| branches.first().cloned())
        .ok_or_else(|| anyhow!("remote {url} has no branches"))?;
    Ok(BranchList { default_branch: default, branches })
}

fn parse_ls_remote(out: &str) -> (Option<String>, Vec<String>) {
    let mut default = None;
    let mut branches = Vec::new();
    for line in out.lines() {
        let Some((left, name)) = line.split_once('\t') else { continue };
        if let Some(target) = left.strip_prefix("ref: ") {
            if name == "HEAD" {
                default = target.strip_prefix("refs/heads/").map(String::from);
            }
        } else if let Some(b) = name.strip_prefix("refs/heads/") {
            branches.push(b.to_string());
        }
    }
    branches.sort();
    (default, branches)
}

/// Git common dir of a worktree (absolute). Equal to `<workspace>/.git` for clones.
pub async fn common_dir(workspace: &Path) -> Result<PathBuf> {
    let out = Git::new(workspace)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .run()
        .await?;
    Ok(PathBuf::from(out.trim()))
}

pub async fn head_sha(workspace: &Path) -> Result<String> {
    Ok(Git::new(workspace).args(["rev-parse", "--verify", "HEAD"]).run().await?.trim().to_string())
}

/// Stage everything and commit as jobless-developer. Returns the new sha, or `None` if clean.
pub async fn commit_all(workspace: &Path, message: &str) -> Result<Option<String>> {
    Git::new(workspace).args(["add", "-A"]).run().await.context("staging changes")?;
    let staged = Git::new(workspace).args(["diff", "--cached", "--quiet", "--no-ext-diff"]).run_status().await?;
    match staged.code {
        Some(0) => return Ok(None),
        Some(1) => {}
        _ => return Err(staged.error()),
    }
    Git::new(workspace)
        .identity()
        .no_hooks()
        .args(["-c", "commit.gpgsign=false", "commit", "-q", "--no-verify", "--allow-empty-message", "-F", "-"])
        .stdin(message)
        .run()
        .await
        .context("committing changes")?;
    head_sha(workspace).await.map(Some)
}

/// `reset --hard <sha>` + `clean -fd` (used by stage retry).
pub async fn reset_hard(workspace: &Path, sha: &str) -> Result<()> {
    Git::new(workspace).args(["reset", "-q", "--hard", sha]).run().await.with_context(|| format!("resetting to {sha}"))?;
    Git::new(workspace).args(["clean", "-q", "-fd"]).run().await.context("cleaning untracked files")?;
    Ok(())
}

/// Structured diff `base_sha..HEAD` including uncommitted changes.
///
/// Compares `base_sha` to the working tree: committed, staged, unstaged and untracked
/// (non-ignored) files. See [`diff_text`].
pub async fn diff(workspace: &Path, base_sha: &str) -> Result<Vec<FileDiff>> {
    Ok(parse_unified_diff(&diff_text(workspace, base_sha).await?))
}

/// Plain unified diff `base_sha..HEAD` (for agent prompts).
///
/// Compares `base_sha` to the working tree including uncommitted and untracked (non-ignored)
/// files. Implementation: copy the worktree's index to a temp file, `git add -A` into that copy
/// (`GIT_INDEX_FILE`), then `git diff --cached <base_sha>`; the real index is never touched.
pub async fn diff_text(workspace: &Path, base_sha: &str) -> Result<String> {
    let index = Git::new(workspace)
        .args(["rev-parse", "--path-format=absolute", "--git-path", "index"])
        .run()
        .await?;
    let index = PathBuf::from(index.trim());
    let temp = TempIndex::new()?;
    if index.exists() {
        std::fs::copy(&index, &temp.0).with_context(|| format!("copying {}", index.display()))?;
    }
    Git::new(workspace)
        .env("GIT_INDEX_FILE", &temp.0)
        .args(["add", "-A"])
        .run()
        .await
        .context("staging working tree into temporary index")?;
    Git::new(workspace)
        .env("GIT_INDEX_FILE", &temp.0)
        .args([
            "-c",
            "core.quotePath=false",
            "diff",
            "--cached",
            "--no-color",
            "--no-ext-diff",
            "--no-textconv",
            "--no-relative",
            "-M",
            "--src-prefix=a/",
            "--dst-prefix=b/",
            base_sha,
            "--",
        ])
        .run()
        .await
        .with_context(|| format!("diffing working tree against {base_sha}"))
}

/// Push `branch` to `remote_url`. SSH remotes push over the user's SSH keys; HTTP(S) remotes use
/// `auth`'s token.
pub async fn push(workspace: &Path, remote_url: &str, branch: &str, auth: &GitAuth) -> Result<()> {
    let (url, auth) = transport(remote_url, Some(auth));
    let refspec = format!("refs/heads/{branch}:refs/heads/{branch}");
    Git::new(workspace)
        .auth(&url, auth)
        .no_hooks()
        .args(["push", "--no-verify", "--porcelain", "--", &url, &refspec])
        .run()
        .await
        .with_context(|| format!("pushing {branch} to {url}"))?;
    tracing::info!(branch, url, "pushed branch");
    Ok(())
}

// ---------------------------------------------------------------------------------------------
// Remote URLs

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteScheme {
    Http,
    Https,
    /// `ssh://` and scp-like `user@host:path`.
    Ssh,
    Git,
}

/// A parsed remote URL. `host` is lowercase; `path` has no leading/trailing `/` and no `.git`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteUrl {
    pub scheme: RemoteScheme,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
}

impl RemoteUrl {
    /// Port with the scheme default folded to `None` (http 80 / https 443).
    pub fn effective_web_port(&self) -> Option<u16> {
        match (self.scheme, self.port) {
            (RemoteScheme::Https, Some(443)) | (RemoteScheme::Http, Some(80)) => None,
            (_, p) => p,
        }
    }
}

/// Parse `https://`, `http://`, `ssh://`, `git://` and scp-like (`git@host:path`) remote URLs.
/// Local paths and `file://` URLs → `None`.
pub fn parse_remote_url(url: &str) -> Option<RemoteUrl> {
    let url = url.trim();
    let (scheme, authority, path) = if let Some((scheme, rest)) = url.split_once("://") {
        let scheme = match scheme.to_ascii_lowercase().as_str() {
            "https" => RemoteScheme::Https,
            "http" => RemoteScheme::Http,
            "ssh" | "git+ssh" | "ssh+git" => RemoteScheme::Ssh,
            "git" => RemoteScheme::Git,
            _ => return None,
        };
        let (authority, path) = rest.split_once('/').unwrap_or((rest, ""));
        (scheme, authority, path)
    } else {
        // scp-like: `[user@]host:path`, no `/` before the colon.
        let (authority, path) = url.split_once(':')?;
        if authority.is_empty() || authority.contains('/') || authority.contains('\\') {
            return None;
        }
        (RemoteScheme::Ssh, authority, path)
    };
    let host_port = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let (host, port) = split_host_port(host_port, url.contains("://"))?;
    if host.is_empty() {
        return None;
    }
    let path = path.trim_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path).trim_end_matches('/');
    Some(RemoteUrl { scheme, host: host.to_ascii_lowercase(), port, path: path.to_string() })
}

fn split_host_port(s: &str, allow_port: bool) -> Option<(&str, Option<u16>)> {
    if let Some(rest) = s.strip_prefix('[') {
        let (host, after) = rest.split_once(']')?;
        let port = match after.strip_prefix(':') {
            Some(p) if allow_port && !p.is_empty() => Some(p.parse().ok()?),
            _ => None,
        };
        return Some((host, port));
    }
    match s.rsplit_once(':') {
        Some((host, p)) if allow_port => Some((host, if p.is_empty() { None } else { Some(p.parse().ok()?) })),
        _ => Some((s, None)),
    }
}

/// HTTPS form of a remote URL: `git@host:path(.git)` / `ssh://git@host[:port]/path` /
/// `git://host/path` → `https://host/path.git` (SSH ports dropped). HTTP(S) URLs keep scheme and
/// port but lose any userinfo.
pub fn https_remote_url(url: &str) -> Result<String> {
    let parsed = parse_remote_url(url).ok_or_else(|| anyhow!("unsupported remote URL: {url}"))?;
    if parsed.path.is_empty() {
        bail!("remote URL {url} has no repository path");
    }
    let host = if parsed.host.contains(':') { format!("[{}]", parsed.host) } else { parsed.host.clone() };
    Ok(match parsed.scheme {
        RemoteScheme::Http | RemoteScheme::Https => {
            let scheme = if parsed.scheme == RemoteScheme::Http { "http" } else { "https" };
            let port = parsed.port.map(|p| format!(":{p}")).unwrap_or_default();
            format!("{scheme}://{host}{port}/{}.git", parsed.path)
        }
        RemoteScheme::Ssh | RemoteScheme::Git => {
            let host = if host == "ssh.github.com" { "github.com".to_string() } else { host };
            format!("https://{host}/{}.git", parsed.path)
        }
    })
}

// ---------------------------------------------------------------------------------------------
// Command runner

struct Git {
    cmd: Command,
    display: Vec<String>,
    stdin: Option<Vec<u8>>,
    config: Vec<(String, String)>,
}

struct Output {
    code: Option<i32>,
    stdout: String,
    stderr: String,
    display: String,
    /// Token auth was configured for this command.
    authed: bool,
}

impl Output {
    fn success(&self) -> bool {
        self.code == Some(0)
    }

    fn error(&self) -> anyhow::Error {
        let msg = self.stderr.trim();
        let msg = if msg.is_empty() { self.stdout.trim() } else { msg };
        let auth_failed = ["Authentication failed", "could not read Username", "askpass", "returned error: 401", "returned error: 403"]
            .iter()
            .any(|p| msg.contains(p));
        let hint = match (auth_failed, self.authed) {
            (true, true) => " (the host rejected the access token)",
            (true, false) => " (authentication required: add a host account with a token for this host)",
            _ => "",
        };
        match self.code {
            Some(code) => anyhow!("`{}` exited with {code}: {msg}{hint}", self.display),
            None => anyhow!("`{}` was terminated by a signal: {msg}", self.display),
        }
    }
}

impl Git {
    fn new(dir: &Path) -> Self {
        let mut cmd = Command::new("git");
        cmd.current_dir(dir)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .env_remove("GIT_CONFIG_COUNT")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        Self { cmd, display: vec!["git".into()], stdin: None, config: Vec::new() }
    }

    fn arg(mut self, arg: impl AsRef<std::ffi::OsStr>) -> Self {
        self.display.push(arg.as_ref().to_string_lossy().into_owned());
        self.cmd.arg(arg);
        self
    }

    fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: AsRef<std::ffi::OsStr>,
    {
        for a in args {
            self = self.arg(a);
        }
        self
    }

    fn env(mut self, key: &str, value: impl AsRef<std::ffi::OsStr>) -> Self {
        self.cmd.env(key, value);
        self
    }

    fn stdin(mut self, input: &str) -> Self {
        self.stdin = Some(input.as_bytes().to_vec());
        self.cmd.stdin(Stdio::piped());
        self
    }

    fn identity(mut self) -> Self {
        for (k, v) in [
            ("GIT_AUTHOR_NAME", AUTHOR_NAME),
            ("GIT_AUTHOR_EMAIL", AUTHOR_EMAIL),
            ("GIT_COMMITTER_NAME", AUTHOR_NAME),
            ("GIT_COMMITTER_EMAIL", AUTHOR_EMAIL),
        ] {
            self.cmd.env(k, v);
        }
        self.args(["-c", &format!("user.name={AUTHOR_NAME}"), "-c", &format!("user.email={AUTHOR_EMAIL}")])
    }

    fn no_hooks(self) -> Self {
        self.args(["-c", "core.hooksPath=/dev/null"])
    }

    /// Token auth for HTTPS requests to `url`'s origin; also disables credential helpers so a
    /// rejected token fails instead of falling back to stored credentials.
    fn auth(mut self, url: &str, auth: Option<&GitAuth>) -> Self {
        let Some(auth) = auth else { return self };
        let Some(parsed) = parse_remote_url(url).filter(|u| matches!(u.scheme, RemoteScheme::Http | RemoteScheme::Https)) else {
            return self;
        };
        let scheme = if parsed.scheme == RemoteScheme::Http { "http" } else { "https" };
        let host = if parsed.host.contains(':') { format!("[{}]", parsed.host) } else { parsed.host };
        let port = parsed.port.map(|p| format!(":{p}")).unwrap_or_default();
        let basic = BASE64_STANDARD.encode(format!("{}:{}", auth.username, auth.token));
        self.config.push(("credential.helper".into(), String::new()));
        self.config.push((format!("http.{scheme}://{host}{port}/.extraHeader"), format!("Authorization: Basic {basic}")));
        self
    }

    async fn run_status(mut self) -> Result<Output> {
        if !self.config.is_empty() {
            self.cmd.env("GIT_CONFIG_COUNT", self.config.len().to_string());
            for (i, (k, v)) in self.config.iter().enumerate() {
                self.cmd.env(format!("GIT_CONFIG_KEY_{i}"), k);
                self.cmd.env(format!("GIT_CONFIG_VALUE_{i}"), v);
            }
        }
        let cmdline = self.display.join(" ");
        let authed = !self.config.is_empty();
        tracing::debug!(cmd = %cmdline, "running git");
        let mut child = self.cmd.spawn().with_context(|| format!("spawning `{cmdline}` (is git installed?)"))?;
        if let Some(input) = self.stdin.take() {
            use tokio::io::AsyncWriteExt;
            let mut stdin = child.stdin.take().expect("stdin piped");
            stdin.write_all(&input).await.with_context(|| format!("writing stdin of `{cmdline}`"))?;
            drop(stdin);
        }
        let out = child.wait_with_output().await.with_context(|| format!("running `{cmdline}`"))?;
        Ok(Output {
            code: out.status.code(),
            stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
            stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
            display: cmdline,
            authed,
        })
    }

    /// Run; non-zero exit is an error carrying stderr. Returns stdout.
    async fn run(self) -> Result<String> {
        let out = self.run_status().await?;
        if out.success() { Ok(out.stdout) } else { Err(out.error()) }
    }
}

async fn resolve_commit(repo: &Path, rev: &str) -> Result<String> {
    for candidate in [rev.to_string(), format!("refs/remotes/origin/{rev}")] {
        let out = Git::new(repo)
            .args(["rev-parse", "--verify", "--quiet", "--end-of-options", &format!("{candidate}^{{commit}}")])
            .run_status()
            .await?;
        if out.success() {
            return Ok(out.stdout.trim().to_string());
        }
    }
    bail!("cannot resolve `{rev}` to a commit in {}", repo.display())
}

fn ensure_parent(workspace: &Path) -> Result<()> {
    if let Some(parent) = workspace.parent() {
        std::fs::create_dir_all(parent).with_context(|| format!("creating {}", parent.display()))?;
    }
    Ok(())
}

struct TempIndex(PathBuf);

impl TempIndex {
    fn new() -> Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let name: OsString = format!(
            "jobless-developer-index-{}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0)
        )
        .into();
        Ok(Self(std::env::temp_dir().join(name)))
    }
}

impl Drop for TempIndex {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
        let mut lock = self.0.clone().into_os_string();
        lock.push(".lock");
        let _ = std::fs::remove_file(lock);
    }
}

// ---------------------------------------------------------------------------------------------
// Unified diff parsing

/// Parse `git diff` unified output into structured file diffs.
///
/// Expects `git diff --no-color --no-ext-diff [-M]` output with `a/`/`b/` prefixes; handles
/// added/deleted/renamed/copied/mode-only/binary files, C-quoted paths, hunk headers with omitted
/// counts and `\ No newline at end of file` markers (which are dropped).
pub fn parse_unified_diff(text: &str) -> Vec<FileDiff> {
    let mut files = Vec::new();
    let mut cur: Option<FileBuilder> = None;
    // Remaining old/new line counts of the current hunk.
    let (mut old_rem, mut new_rem) = (0u32, 0u32);
    let (mut old_no, mut new_no) = (0u32, 0u32);

    for line in text.split('\n') {
        let in_hunk = old_rem > 0 || new_rem > 0;
        if in_hunk && let Some(file) = cur.as_mut() {
            let hunk = file.hunks.last_mut().expect("hunk open");
            let (kind, body) = match line.as_bytes().first() {
                Some(b'+') => (DiffLineKind::Add, &line[1..]),
                Some(b'-') => (DiffLineKind::Del, &line[1..]),
                Some(b' ') => (DiffLineKind::Context, &line[1..]),
                Some(b'\\') => continue,
                // Some tools strip the space of empty context lines.
                None => (DiffLineKind::Context, ""),
                Some(_) => {
                    // Malformed/truncated hunk: fall through to header parsing.
                    old_rem = 0;
                    new_rem = 0;
                    if !handle_header(line, &mut cur, &mut files, &mut old_rem, &mut new_rem, &mut old_no, &mut new_no) {
                        tracing::debug!(line, "unparsed diff line");
                    }
                    continue;
                }
            };
            let (o, n) = match kind {
                DiffLineKind::Add => {
                    new_rem = new_rem.saturating_sub(1);
                    new_no += 1;
                    (None, Some(new_no - 1))
                }
                DiffLineKind::Del => {
                    old_rem = old_rem.saturating_sub(1);
                    old_no += 1;
                    (Some(old_no - 1), None)
                }
                DiffLineKind::Context => {
                    old_rem = old_rem.saturating_sub(1);
                    new_rem = new_rem.saturating_sub(1);
                    old_no += 1;
                    new_no += 1;
                    (Some(old_no - 1), Some(new_no - 1))
                }
            };
            hunk.lines.push(DiffLine { kind, old_no: o, new_no: n, text: body.to_string() });
            continue;
        }
        handle_header(line, &mut cur, &mut files, &mut old_rem, &mut new_rem, &mut old_no, &mut new_no);
    }
    if let Some(file) = cur.take() {
        files.push(file.finish());
    }
    files
}

/// Handles a line outside a hunk. Returns whether it was recognized.
fn handle_header(
    line: &str,
    cur: &mut Option<FileBuilder>,
    files: &mut Vec<FileDiff>,
    old_rem: &mut u32,
    new_rem: &mut u32,
    old_no: &mut u32,
    new_no: &mut u32,
) -> bool {
    if let Some(rest) = line.strip_prefix("diff --git ") {
        if let Some(file) = cur.take() {
            files.push(file.finish());
        }
        let (old, new) = parse_git_header_paths(rest);
        *cur = Some(FileBuilder { header_old: old, header_new: new, ..FileBuilder::default() });
        return true;
    }
    let Some(file) = cur.as_mut() else { return false };
    if line.starts_with("@@ ") {
        let Some((os, oc, ns, nc)) = parse_hunk_header(line) else { return false };
        *old_rem = oc;
        *new_rem = nc;
        *old_no = os;
        *new_no = ns;
        file.hunks.push(DiffHunk { header: line.to_string(), lines: Vec::new() });
        return true;
    }
    if line.starts_with("new file mode ") {
        file.change = Some(FileChange::Added);
    } else if line.starts_with("deleted file mode ") {
        file.change = Some(FileChange::Deleted);
    } else if let Some(p) = line.strip_prefix("rename from ") {
        file.change = Some(FileChange::Renamed);
        file.old_path = Some(unquote(p));
    } else if let Some(p) = line.strip_prefix("rename to ") {
        file.change = Some(FileChange::Renamed);
        file.new_path = Some(unquote(p));
    } else if let Some(p) = line.strip_prefix("copy from ") {
        file.change = Some(FileChange::Added);
        file.old_path = Some(unquote(p));
    } else if let Some(p) = line.strip_prefix("copy to ") {
        file.change = Some(FileChange::Added);
        file.new_path = Some(unquote(p));
    } else if let Some(p) = line.strip_prefix("--- ") {
        file.minus = Some(strip_side(p, "a/"));
    } else if let Some(p) = line.strip_prefix("+++ ") {
        file.plus = Some(strip_side(p, "b/"));
    } else if line.starts_with("Binary files ") || line == "GIT binary patch" {
        file.binary = true;
    } else if !(line.starts_with("index ")
        || line.starts_with("old mode ")
        || line.starts_with("new mode ")
        || line.starts_with("similarity index ")
        || line.starts_with("dissimilarity index ")
        || line.starts_with('\\'))
    {
        return false;
    }
    true
}

#[derive(Default)]
struct FileBuilder {
    header_old: Option<String>,
    header_new: Option<String>,
    old_path: Option<String>,
    new_path: Option<String>,
    /// `None` inside = `/dev/null`.
    minus: Option<Option<String>>,
    plus: Option<Option<String>>,
    change: Option<FileChange>,
    binary: bool,
    hunks: Vec<DiffHunk>,
}

impl FileBuilder {
    fn finish(self) -> FileDiff {
        let change = self.change.unwrap_or(match (&self.minus, &self.plus) {
            (Some(None), _) => FileChange::Added,
            (_, Some(None)) => FileChange::Deleted,
            _ => FileChange::Modified,
        });
        let minus = self.minus.flatten();
        let plus = self.plus.flatten();
        let new_path = self.new_path.or(plus).or(self.header_new.clone());
        let old_path = self.old_path.or(minus).or(self.header_old.clone());
        let path = match change {
            FileChange::Deleted => old_path.clone().or(new_path.clone()),
            _ => new_path.clone().or(old_path.clone()),
        }
        .unwrap_or_default();
        let old_path = match change {
            FileChange::Renamed => old_path,
            FileChange::Added => old_path.filter(|o| *o != path && self.header_old.as_ref() != self.header_new.as_ref()),
            _ => None,
        };
        FileDiff { path, old_path, change, binary: self.binary, hunks: self.hunks }
    }
}

/// `--- a/path` / `+++ b/path` side; `/dev/null` → `None`.
fn strip_side(raw: &str, prefix: &str) -> Option<String> {
    // Git appends a tab after paths containing spaces in some versions.
    let raw = raw.strip_suffix('\t').unwrap_or(raw);
    if raw == "/dev/null" {
        return None;
    }
    let p = unquote(raw);
    Some(p.strip_prefix(prefix).map(str::to_string).unwrap_or(p))
}

/// Paths from `diff --git a/<old> b/<new>`. Ambiguous for unquoted paths containing ` b/`; we
/// assume old == new in that case (renames carry explicit `rename from/to` lines).
fn parse_git_header_paths(rest: &str) -> (Option<String>, Option<String>) {
    if rest.starts_with('"') {
        let Some((old, after)) = take_quoted(rest) else { return (None, None) };
        let after = after.trim_start();
        let new = if after.starts_with('"') { take_quoted(after).map(|(n, _)| n) } else { Some(after.to_string()) };
        return (old.strip_prefix("a/").map(String::from), new.and_then(|n| n.strip_prefix("b/").map(String::from)));
    }
    if rest.ends_with('"')
        && let Some(idx) = rest.find(" \"")
    {
        let old = &rest[..idx];
        let new = take_quoted(&rest[idx + 1..]).map(|(n, _)| n);
        return (old.strip_prefix("a/").map(String::from), new.and_then(|n| n.strip_prefix("b/").map(String::from)));
    }
    // Symmetric `a/P b/P`.
    if rest.len() >= 5 && (rest.len() - 5) % 2 == 0 {
        let l = (rest.len() - 5) / 2;
        if rest.is_char_boundary(2 + l)
            && rest.is_char_boundary(l + 5)
            && rest.starts_with("a/")
            && &rest[2 + l..l + 5] == " b/"
            && rest[2..2 + l] == rest[l + 5..]
        {
            let p = rest[2..2 + l].to_string();
            return (Some(p.clone()), Some(p));
        }
    }
    match rest.find(" b/") {
        Some(idx) => (rest[..idx].strip_prefix("a/").map(String::from), Some(rest[idx + 3..].to_string())),
        None => (None, None),
    }
}

/// `@@ -a[,b] +c[,d] @@` → (a, b, c, d).
fn parse_hunk_header(line: &str) -> Option<(u32, u32, u32, u32)> {
    let rest = line.strip_prefix("@@ -")?;
    let (ranges, _) = rest.split_once(" @@")?;
    let (old, new) = ranges.split_once(" +")?;
    let range = |r: &str| -> Option<(u32, u32)> {
        match r.split_once(',') {
            Some((s, c)) => Some((s.parse().ok()?, c.parse().ok()?)),
            None => Some((r.parse().ok()?, 1)),
        }
    };
    let (os, oc) = range(old)?;
    let (ns, nc) = range(new)?;
    Some((os, oc, ns, nc))
}

/// Unquote a git C-style quoted path (`"a/t\303\251st\tx"`); unquoted input is returned as is.
fn unquote(s: &str) -> String {
    if s.len() >= 2 && s.starts_with('"') && s.ends_with('"') {
        if let Some((v, rest)) = take_quoted(s)
            && rest.is_empty()
        {
            return v;
        }
    }
    s.to_string()
}

/// Parse a leading quoted string; returns the value and the remainder after the closing quote.
fn take_quoted(s: &str) -> Option<(String, &str)> {
    let bytes = s.as_bytes();
    if bytes.first() != Some(&b'"') {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 1;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => return Some((String::from_utf8_lossy(&out).into_owned(), &s[i + 1..])),
            b'\\' => {
                let c = *bytes.get(i + 1)?;
                i += 2;
                match c {
                    b'n' => out.push(b'\n'),
                    b't' => out.push(b'\t'),
                    b'r' => out.push(b'\r'),
                    b'a' => out.push(7),
                    b'b' => out.push(8),
                    b'f' => out.push(12),
                    b'v' => out.push(11),
                    b'0'..=b'7' => {
                        let mut v = u32::from(c - b'0');
                        for _ in 0..2 {
                            match bytes.get(i) {
                                Some(d @ b'0'..=b'7') => {
                                    v = v * 8 + u32::from(d - b'0');
                                    i += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push(v as u8);
                    }
                    other => out.push(other),
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kinds(h: &DiffHunk) -> String {
        h.lines
            .iter()
            .map(|l| match l.kind {
                DiffLineKind::Add => '+',
                DiffLineKind::Del => '-',
                DiffLineKind::Context => ' ',
            })
            .collect()
    }

    #[test]
    fn parses_modified_file_with_line_numbers() {
        let text = "diff --git a/src/lib.rs b/src/lib.rs
index 1111111..2222222 100644
--- a/src/lib.rs
+++ b/src/lib.rs
@@ -1,4 +1,4 @@ fn main() {
 one
-two
+TWO
 three

@@ -10 +10,2 @@
 ten
+--- not a header
";
        let files = parse_unified_diff(text);
        assert_eq!(files.len(), 1);
        let f = &files[0];
        assert_eq!(f.path, "src/lib.rs");
        assert_eq!(f.change, FileChange::Modified);
        assert!(f.old_path.is_none());
        assert!(!f.binary);
        assert_eq!(f.hunks.len(), 2);
        assert_eq!(f.hunks[0].header, "@@ -1,4 +1,4 @@ fn main() {");
        assert_eq!(kinds(&f.hunks[0]), " -+  ");
        let l = &f.hunks[0].lines;
        assert_eq!((l[1].old_no, l[1].new_no, l[1].text.as_str()), (Some(2), None, "two"));
        assert_eq!((l[2].old_no, l[2].new_no, l[2].text.as_str()), (None, Some(2), "TWO"));
        assert_eq!((l[4].old_no, l[4].new_no, l[4].text.as_str()), (Some(4), Some(4), ""));
        assert_eq!(kinds(&f.hunks[1]), " +");
        assert_eq!(f.hunks[1].lines[1].text, "--- not a header");
        assert_eq!(f.hunks[1].lines[1].new_no, Some(11));
    }

    #[test]
    fn parses_added_deleted_and_no_newline() {
        let text = "diff --git a/new.txt b/new.txt
new file mode 100644
index 0000000..3b18e51
--- /dev/null
+++ b/new.txt
@@ -0,0 +1,2 @@
+hello
+world
\\ No newline at end of file
diff --git a/old.txt b/old.txt
deleted file mode 100644
index 3b18e51..0000000
--- a/old.txt
+++ /dev/null
@@ -1 +0,0 @@
-bye
diff --git a/empty b/empty
new file mode 100644
index 0000000..e69de29
diff --git a/nl.txt b/nl.txt
index 1..2 100644
--- a/nl.txt
+++ b/nl.txt
@@ -1 +1 @@
-x
\\ No newline at end of file
+x
";
        let files = parse_unified_diff(text);
        assert_eq!(files.len(), 4);
        assert_eq!((files[0].path.as_str(), files[0].change), ("new.txt", FileChange::Added));
        assert_eq!(kinds(&files[0].hunks[0]), "++");
        assert_eq!(files[0].hunks[0].lines[1].new_no, Some(2));
        assert_eq!((files[1].path.as_str(), files[1].change), ("old.txt", FileChange::Deleted));
        assert_eq!(files[1].hunks[0].lines[0].old_no, Some(1));
        assert_eq!((files[2].path.as_str(), files[2].change), ("empty", FileChange::Added));
        assert!(files[2].hunks.is_empty());
        assert_eq!((files[3].path.as_str(), files[3].change), ("nl.txt", FileChange::Modified));
        assert_eq!(kinds(&files[3].hunks[0]), "-+");
    }

    #[test]
    fn parses_rename_and_binary() {
        let text = "diff --git a/old name.txt b/new name.txt
similarity index 90%
rename from old name.txt
rename to new name.txt
index 1..2 100644
--- a/old name.txt
+++ b/new name.txt
@@ -1,2 +1,2 @@
 a
-b
+c
diff --git a/pure.rs b/moved/pure.rs
similarity index 100%
rename from pure.rs
rename to moved/pure.rs
diff --git a/img.png b/img.png
new file mode 100644
index 0000000..abc
Binary files /dev/null and b/img.png differ
diff --git a/bin.dat b/bin.dat
index 1..2 100644
Binary files a/bin.dat and b/bin.dat differ
diff --git a/script.sh b/script.sh
old mode 100644
new mode 100755
";
        let files = parse_unified_diff(text);
        assert_eq!(files.len(), 5);
        assert_eq!(files[0].change, FileChange::Renamed);
        assert_eq!(files[0].path, "new name.txt");
        assert_eq!(files[0].old_path.as_deref(), Some("old name.txt"));
        assert_eq!(kinds(&files[0].hunks[0]), " -+");
        assert_eq!(files[1].change, FileChange::Renamed);
        assert_eq!(files[1].path, "moved/pure.rs");
        assert_eq!(files[1].old_path.as_deref(), Some("pure.rs"));
        assert!(files[1].hunks.is_empty());
        assert_eq!((files[2].path.as_str(), files[2].change, files[2].binary), ("img.png", FileChange::Added, true));
        assert_eq!((files[3].path.as_str(), files[3].change, files[3].binary), ("bin.dat", FileChange::Modified, true));
        assert_eq!((files[4].path.as_str(), files[4].change), ("script.sh", FileChange::Modified));
    }

    #[test]
    fn parses_quoted_paths() {
        let text = "diff --git \"a/t\\303\\251st\\tx.txt\" \"b/t\\303\\251st\\tx.txt\"
new file mode 100644
index 0000000..1
--- /dev/null
+++ \"b/t\\303\\251st\\tx.txt\"
@@ -0,0 +1 @@
+x
diff --git a/with space b/with space
deleted file mode 100644
index 1..0
Binary files a/with space and /dev/null differ
";
        let files = parse_unified_diff(text);
        assert_eq!(files.len(), 2);
        assert_eq!(files[0].path, "tést\tx.txt");
        assert_eq!(files[1].path, "with space");
        assert_eq!(files[1].change, FileChange::Deleted);
        assert!(files[1].binary);
        assert!(parse_unified_diff("").is_empty());
    }

    #[test]
    fn hunk_headers() {
        assert_eq!(parse_hunk_header("@@ -1,4 +1,5 @@ fn x"), Some((1, 4, 1, 5)));
        assert_eq!(parse_hunk_header("@@ -3 +3 @@"), Some((3, 1, 3, 1)));
        assert_eq!(parse_hunk_header("@@ -0,0 +1 @@"), Some((0, 0, 1, 1)));
        assert_eq!(parse_hunk_header("@@ bogus @@"), None);
    }

    #[test]
    fn remote_url_parsing() {
        let u = parse_remote_url("git@github.com:Owner/Repo.git").unwrap();
        assert_eq!((u.scheme, u.host.as_str(), u.port, u.path.as_str()), (RemoteScheme::Ssh, "github.com", None, "Owner/Repo"));
        let u = parse_remote_url("ssh://git@GitLab.example.com:2222/g/s/p.git").unwrap();
        assert_eq!((u.scheme, u.host.as_str(), u.port, u.path.as_str()), (RemoteScheme::Ssh, "gitlab.example.com", Some(2222), "g/s/p"));
        let u = parse_remote_url("https://tok@host.example:8443/a/b/").unwrap();
        assert_eq!((u.scheme, u.host.as_str(), u.port, u.path.as_str()), (RemoteScheme::Https, "host.example", Some(8443), "a/b"));
        assert_eq!(parse_remote_url("https://github.com").unwrap().path, "");
        assert!(parse_remote_url("/Users/me/repo").is_none());
        assert!(parse_remote_url("./repo").is_none());
        assert!(parse_remote_url("file:///tmp/repo").is_none());
        assert!(parse_remote_url("https://host:notaport/x").is_none());
    }

    #[test]
    fn https_conversion() {
        assert_eq!(https_remote_url("git@github.com:o/r.git").unwrap(), "https://github.com/o/r.git");
        assert_eq!(https_remote_url("git@github.com:o/r").unwrap(), "https://github.com/o/r.git");
        assert_eq!(https_remote_url("ssh://git@gitlab.corp:2222/g/s/p.git").unwrap(), "https://gitlab.corp/g/s/p.git");
        assert_eq!(https_remote_url("ssh://git@ssh.github.com:443/o/r.git").unwrap(), "https://github.com/o/r.git");
        assert_eq!(https_remote_url("https://user@github.com/o/r").unwrap(), "https://github.com/o/r.git");
        assert_eq!(https_remote_url("https://git.corp:8443/g/p.git").unwrap(), "https://git.corp:8443/g/p.git");
        assert!(https_remote_url("/local/repo").is_err());
        assert!(https_remote_url("https://github.com/").is_err());
    }

    #[test]
    fn transport_follows_scheme() {
        let auth = GitAuth { username: "x".into(), token: "t".into() };
        // SSH/git remotes keep their URL and never attach the token, even when one is available.
        for ssh in ["git@github.com:o/r.git", "ssh://git@github.com/o/r.git", "git://github.com/o/r.git"] {
            assert!(is_ssh_like(ssh));
            let (url, a) = transport(ssh, Some(&auth));
            assert_eq!(url, ssh);
            assert!(a.is_none());
        }
        // HTTP(S) remotes normalise to HTTPS and attach the token when given.
        assert!(!is_ssh_like("https://github.com/o/r.git"));
        let (url, a) = transport("https://github.com/o/r", Some(&auth));
        assert_eq!(url, "https://github.com/o/r.git");
        assert!(a.is_some());
        let (url, a) = transport("https://github.com/o/r", None);
        assert_eq!(url, "https://github.com/o/r");
        assert!(a.is_none());
    }

    #[test]
    fn ls_remote_parsing() {
        let out = "ref: refs/heads/trunk\tHEAD\nabc\tHEAD\nabc\trefs/heads/trunk\ndef\trefs/heads/feature/x\n";
        let (d, b) = parse_ls_remote(out);
        assert_eq!(d.as_deref(), Some("trunk"));
        assert_eq!(b, vec!["feature/x", "trunk"]);
    }
}
