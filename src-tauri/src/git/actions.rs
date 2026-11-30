use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use anyhow::{Context, Result, anyhow, bail};

use crate::types::{BranchList, DiffHunk, DiffLine, DiffLineKind, FileChange, FileDiff};

use super::connection::{Git, GitAuth, resolve_identity};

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

pub async fn branches(repo: &Path) -> Result<BranchList> {
    let listing = Git::new(repo)
        .args(["for-each-ref", "--format=%(refname:short)", "refs/heads"])
        .run()
        .await
        .context("listing branches")?;
    let mut branches: Vec<String> = listing
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(String::from)
        .collect();

    let origin_head = Git::new(repo)
        .args([
            "symbolic-ref",
            "--quiet",
            "--short",
            "refs/remotes/origin/HEAD",
        ])
        .run_status()
        .await?;
    let mut default = origin_head
        .success()
        .then(|| {
            origin_head
                .stdout
                .trim()
                .strip_prefix("origin/")
                .map(str::to_string)
        })
        .flatten()
        .filter(|s| !s.is_empty());

    if default.is_none() {
        let init = Git::new(repo)
            .args(["config", "--get", "init.defaultBranch"])
            .run_status()
            .await?;
        let init = init.stdout.trim();
        if !init.is_empty() && branches.iter().any(|b| b == init) {
            default = Some(init.to_string());
        }
    }
    if default.is_none() {
        let current = Git::new(repo)
            .args(["symbolic-ref", "--quiet", "--short", "HEAD"])
            .run_status()
            .await?;
        if current.success() && !current.stdout.trim().is_empty() {
            default = Some(current.stdout.trim().to_string());
        }
    }
    let default = default
        .or_else(|| {
            ["main", "master"]
                .into_iter()
                .find(|c| branches.iter().any(|b| b == c))
                .map(String::from)
        })
        .or_else(|| branches.first().cloned())
        .unwrap_or_else(|| "main".to_string());

    if !branches.contains(&default) {
        branches.insert(0, default.clone());
    }
    Ok(BranchList {
        default_branch: default,
        branches,
    })
}

pub async fn create_worktree(
    repo: &Path,
    workspace: &Path,
    branch: &str,
    base_ref: &str,
) -> Result<String> {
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
        .with_context(|| {
            format!(
                "creating worktree {} on branch {branch}",
                workspace.display()
            )
        })?;
    tracing::info!(repo = %repo.display(), workspace = %workspace.display(), branch, base = %sha, "created worktree");
    Ok(sha)
}

pub async fn remove_worktree(repo: &Path, workspace: &Path) -> Result<()> {
    let removed = Git::new(repo)
        .arg("worktree")
        .arg("remove")
        .arg("--force")
        .arg(workspace)
        .run()
        .await;
    if let Err(e) = &removed {
        tracing::warn!(workspace = %workspace.display(), "git worktree remove failed: {e:#}");
    }
    Git::new(repo)
        .args(["worktree", "prune"])
        .run()
        .await
        .context("pruning worktrees")?;
    if workspace.exists() {
        let cause = removed
            .err()
            .map(|e| format!(": {e:#}"))
            .unwrap_or_default();
        bail!(
            "worktree directory {} still exists after removal{cause}",
            workspace.display()
        );
    }
    Ok(())
}

/// Chooses the clone/fetch/push URL. With a host-account token we always use HTTPS, rewriting
/// SSH/`git://` remotes to their HTTPS form so every operation authenticates with the PAT — SSH is
/// never used. Without a token the URL is left untouched.
fn transport<'a>(url: &str, auth: Option<&'a GitAuth>) -> (String, Option<&'a GitAuth>) {
    match auth {
        Some(a) => (
            https_remote_url(url).unwrap_or_else(|_| url.to_string()),
            Some(a),
        ),
        None => (url.to_string(), None),
    }
}

pub fn is_ssh_like(url: &str) -> bool {
    parse_remote_url(url).is_some_and(|u| matches!(u.scheme, RemoteScheme::Ssh | RemoteScheme::Git))
}

/// `origin` is left pointing at the given `url`, or its HTTPS form for SSH inputs (we never use SSH).
pub async fn clone_remote(
    url: &str,
    auth: Option<&GitAuth>,
    workspace: &Path,
    branch: &str,
    base_ref: &str,
) -> Result<String> {
    ensure_parent(workspace)?;
    let (fetch_url, auth) = transport(url, auth);
    let cwd = workspace
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(std::env::temp_dir);
    Git::new(&cwd)
        .auth(&fetch_url, auth)
        .args([
            "clone",
            "--no-checkout",
            "--origin",
            "origin",
            "--",
            &fetch_url,
        ])
        .arg(workspace)
        .run()
        .await
        .with_context(|| format!("cloning {url}"))?;
    // Keep origin on an HTTPS URL our PAT auth can use; for SSH inputs that is the rewritten form.
    let origin_url: &str = if is_ssh_like(url) { &fetch_url } else { url };
    if origin_url != fetch_url.as_str() {
        Git::new(workspace)
            .args(["remote", "set-url", "origin", origin_url])
            .run()
            .await?;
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

pub async fn remote_branches(url: &str, auth: Option<&GitAuth>) -> Result<BranchList> {
    let (fetch_url, auth) = transport(url, auth);
    let out = Git::new(&std::env::temp_dir())
        .auth(&fetch_url, auth)
        .args([
            "ls-remote",
            "--symref",
            "--",
            &fetch_url,
            "HEAD",
            "refs/heads/*",
        ])
        .run()
        .await
        .with_context(|| format!("listing branches of {url}"))?;
    let (default, branches) = parse_ls_remote(&out);
    let default = default
        .or_else(|| {
            ["main", "master"]
                .into_iter()
                .find(|c| branches.iter().any(|b| b == c))
                .map(String::from)
        })
        .or_else(|| branches.first().cloned())
        .ok_or_else(|| anyhow!("remote {url} has no branches"))?;
    Ok(BranchList {
        default_branch: default,
        branches,
    })
}

fn parse_ls_remote(out: &str) -> (Option<String>, Vec<String>) {
    let mut default = None;
    let mut branches = Vec::new();
    for line in out.lines() {
        let Some((left, name)) = line.split_once('\t') else {
            continue;
        };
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

pub async fn common_dir(workspace: &Path) -> Result<PathBuf> {
    let out = Git::new(workspace)
        .args(["rev-parse", "--path-format=absolute", "--git-common-dir"])
        .run()
        .await?;
    Ok(PathBuf::from(out.trim()))
}

pub async fn git_dir(workspace: &Path) -> Result<PathBuf> {
    let out = Git::new(workspace)
        .args(["rev-parse", "--path-format=absolute", "--git-dir"])
        .run()
        .await?;
    Ok(PathBuf::from(out.trim()))
}

pub async fn head_sha(workspace: &Path) -> Result<String> {
    Ok(Git::new(workspace)
        .args(["rev-parse", "--verify", "HEAD"])
        .run()
        .await?
        .trim()
        .to_string())
}

pub async fn commit_all(workspace: &Path, message: &str) -> Result<Option<String>> {
    Git::new(workspace)
        .args(["add", "-A"])
        .run()
        .await
        .context("staging changes")?;
    let staged = Git::new(workspace)
        .args(["diff", "--cached", "--quiet", "--no-ext-diff"])
        .run_status()
        .await?;
    match staged.code {
        Some(0) => return Ok(None),
        Some(1) => {}
        _ => return Err(staged.error()),
    }
    let (name, email) = resolve_identity(workspace).await;
    Git::new(workspace)
        .identity(&name, &email)
        .no_hooks()
        .args([
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "--no-verify",
            "--allow-empty-message",
            "-F",
            "-",
        ])
        .stdin(message)
        .run()
        .await
        .context("committing changes")?;
    head_sha(workspace).await.map(Some)
}

pub async fn reset_hard(workspace: &Path, sha: &str) -> Result<()> {
    Git::new(workspace)
        .args(["reset", "-q", "--hard", sha])
        .run()
        .await
        .with_context(|| format!("resetting to {sha}"))?;
    Git::new(workspace)
        .args(["clean", "-q", "-fd"])
        .run()
        .await
        .context("cleaning untracked files")?;
    Ok(())
}

pub async fn diff(workspace: &Path, base_sha: &str) -> Result<Vec<FileDiff>> {
    Ok(parse_unified_diff(&diff_text(workspace, base_sha).await?))
}

/// Diffs via a temp copy of the index (`GIT_INDEX_FILE`); the real index is never touched.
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

/// Renames a local branch (the worktree may have `old` checked out).
pub async fn rename_branch(workspace: &Path, old: &str, new: &str) -> Result<()> {
    if old == new {
        return Ok(());
    }
    Git::new(workspace)
        .args(["branch", "-m", old, new])
        .run()
        .await
        .with_context(|| format!("renaming branch {old} to {new}"))?;
    Ok(())
}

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

async fn resolve_commit(repo: &Path, rev: &str) -> Result<String> {
    for candidate in [rev.to_string(), format!("refs/remotes/origin/{rev}")] {
        let out = Git::new(repo)
            .args([
                "rev-parse",
                "--verify",
                "--quiet",
                "--end-of-options",
                &format!("{candidate}^{{commit}}"),
            ])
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
        std::fs::create_dir_all(parent)
            .with_context(|| format!("creating {}", parent.display()))?;
    }
    Ok(())
}

struct TempIndex(PathBuf);

impl TempIndex {
    fn new() -> Result<Self> {
        static COUNTER: AtomicU64 = AtomicU64::new(0);
        let name: OsString = format!(
            "sleepy-dev-index-{}-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RemoteScheme {
    Http,
    Https,
    Ssh,
    Git,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteUrl {
    pub scheme: RemoteScheme,
    pub host: String,
    pub port: Option<u16>,
    pub path: String,
}

impl RemoteUrl {
    pub fn effective_web_port(&self) -> Option<u16> {
        match (self.scheme, self.port) {
            (RemoteScheme::Https, Some(443)) | (RemoteScheme::Http, Some(80)) => None,
            (_, p) => p,
        }
    }
}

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
    let path = path
        .strip_suffix(".git")
        .unwrap_or(path)
        .trim_end_matches('/');
    Some(RemoteUrl {
        scheme,
        host: host.to_ascii_lowercase(),
        port,
        path: path.to_string(),
    })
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
        Some((host, p)) if allow_port => Some((
            host,
            if p.is_empty() {
                None
            } else {
                Some(p.parse().ok()?)
            },
        )),
        _ => Some((s, None)),
    }
}

pub fn https_remote_url(url: &str) -> Result<String> {
    let parsed = parse_remote_url(url).ok_or_else(|| anyhow!("unsupported remote URL: {url}"))?;
    if parsed.path.is_empty() {
        bail!("remote URL {url} has no repository path");
    }
    let host = if parsed.host.contains(':') {
        format!("[{}]", parsed.host)
    } else {
        parsed.host.clone()
    };
    Ok(match parsed.scheme {
        RemoteScheme::Http | RemoteScheme::Https => {
            let scheme = if parsed.scheme == RemoteScheme::Http {
                "http"
            } else {
                "https"
            };
            let port = parsed.port.map(|p| format!(":{p}")).unwrap_or_default();
            // Azure's HTTPS clone URLs carry no `.git` suffix.
            let suffix = if parsed.host == "dev.azure.com" {
                ""
            } else {
                ".git"
            };
            format!("{scheme}://{host}{port}/{}{suffix}", parsed.path)
        }
        RemoteScheme::Ssh | RemoteScheme::Git if parsed.host == "ssh.dev.azure.com" => {
            // v3/{org}/{project}/{repo} -> dev.azure.com/{org}/{project}/_git/{repo}
            let segs: Vec<&str> = parsed.path.split('/').filter(|s| !s.is_empty()).collect();
            match segs.as_slice() {
                ["v3", org, project, repo] => {
                    format!("https://dev.azure.com/{org}/{project}/_git/{repo}")
                }
                _ => bail!("unsupported Azure DevOps SSH URL: {url}"),
            }
        }
        RemoteScheme::Ssh | RemoteScheme::Git => {
            let host = if host == "ssh.github.com" {
                "github.com".to_string()
            } else {
                host
            };
            format!("https://{host}/{}.git", parsed.path)
        }
    })
}

pub fn parse_unified_diff(text: &str) -> Vec<FileDiff> {
    let mut files = Vec::new();
    let mut cur: Option<FileBuilder> = None;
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
                    if !handle_header(
                        line,
                        &mut cur,
                        &mut files,
                        &mut old_rem,
                        &mut new_rem,
                        &mut old_no,
                        &mut new_no,
                    ) {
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
            hunk.lines.push(DiffLine {
                kind,
                old_no: o,
                new_no: n,
                text: body.to_string(),
            });
            continue;
        }
        handle_header(
            line,
            &mut cur,
            &mut files,
            &mut old_rem,
            &mut new_rem,
            &mut old_no,
            &mut new_no,
        );
    }
    if let Some(file) = cur.take() {
        files.push(file.finish());
    }
    files
}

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
        *cur = Some(FileBuilder {
            header_old: old,
            header_new: new,
            ..FileBuilder::default()
        });
        return true;
    }
    let Some(file) = cur.as_mut() else {
        return false;
    };
    if line.starts_with("@@ ") {
        let Some((os, oc, ns, nc)) = parse_hunk_header(line) else {
            return false;
        };
        *old_rem = oc;
        *new_rem = nc;
        *old_no = os;
        *new_no = ns;
        file.hunks.push(DiffHunk {
            header: line.to_string(),
            lines: Vec::new(),
        });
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
            FileChange::Added => old_path
                .filter(|o| *o != path && self.header_old.as_ref() != self.header_new.as_ref()),
            _ => None,
        };
        FileDiff {
            path,
            old_path,
            change,
            binary: self.binary,
            hunks: self.hunks,
        }
    }
}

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
#[allow(clippy::manual_is_multiple_of)]
fn parse_git_header_paths(rest: &str) -> (Option<String>, Option<String>) {
    if rest.starts_with('"') {
        let Some((old, after)) = take_quoted(rest) else {
            return (None, None);
        };
        let after = after.trim_start();
        let new = if after.starts_with('"') {
            take_quoted(after).map(|(n, _)| n)
        } else {
            Some(after.to_string())
        };
        return (
            old.strip_prefix("a/").map(String::from),
            new.and_then(|n| n.strip_prefix("b/").map(String::from)),
        );
    }
    if rest.ends_with('"')
        && let Some(idx) = rest.find(" \"")
    {
        let old = &rest[..idx];
        let new = take_quoted(&rest[idx + 1..]).map(|(n, _)| n);
        return (
            old.strip_prefix("a/").map(String::from),
            new.and_then(|n| n.strip_prefix("b/").map(String::from)),
        );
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
        Some(idx) => (
            rest[..idx].strip_prefix("a/").map(String::from),
            Some(rest[idx + 3..].to_string()),
        ),
        None => (None, None),
    }
}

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

#[allow(clippy::collapsible_if)]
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
