//! Host-side stages and workspace lifecycle: Prepare (workspace, config snapshot, image, network),
//! Push (push + open PR/MR) and workspace removal.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use tokio_util::sync::CancellationToken;

use super::stage::{StageCtx, load_base_config};
use super::{Cancelled, Orchestrator};
use crate::config::secrets;
use crate::db::RunPatch;
use crate::git::host as githost;
use crate::git::{self, GitAuth};
use crate::runtime::ImageSpec;
use crate::state::run_dir;
use crate::types::*;

/// Name of the repo config dir snapshotted at Prepare.
const CONFIG_DIR: &str = ".jobless-developer";

impl Orchestrator {
    pub(crate) async fn prepare(
        &self,
        ctx: &StageCtx,
        cancel: &CancellationToken,
    ) -> Result<Option<String>> {
        let run = self.db.get_run(&ctx.run_id).await?;
        let repo = self.db.get_repo(run.repo_id).await?;
        let settings = self.db.get_settings().await?;
        let runtime = self.runtime.get().await?;
        self.db.start_stage(ctx.stage_id, None).await?;
        self.touch(&run.id).await;

        let rdir = run_dir(&self.data_dir, &run.id);
        let ws = rdir.join("workspace");
        let base_sha = match (&run.workspace_path, &run.base_sha) {
            (Some(path), Some(sha)) if Path::new(path).join(".git").exists() => {
                ctx.log("info", format!("reusing workspace {path} at {sha}"));
                git::reset_hard(Path::new(path), sha).await?;
                sha.clone()
            }
            _ => {
                let sha = match repo.kind {
                    RepoKind::Local => {
                        let local = PathBuf::from(
                            repo.local_path
                                .as_deref()
                                .context("local repo has no path")?,
                        );
                        ctx.log(
                            "info",
                            format!(
                                "creating worktree of {} on branch {} from {}",
                                local.display(),
                                run.branch,
                                run.base_branch
                            ),
                        );
                        git::create_worktree(&local, &ws, &run.branch, &run.base_branch).await?
                    }
                    RepoKind::Remote => {
                        let url = repo
                            .remote_url
                            .as_deref()
                            .context("remote repo has no URL")?;
                        if ws.exists() {
                            tokio::fs::remove_dir_all(&ws)
                                .await
                                .with_context(|| format!("removing stale {}", ws.display()))?;
                        }
                        let auth = self.repo_auth(&repo).await?;
                        ctx.log("info", format!("cloning {url} ({})", run.base_branch));
                        git::clone_remote(url, auth.as_ref(), &ws, &run.branch, &run.base_branch)
                            .await?
                    }
                };
                let patch = RunPatch {
                    base_sha: Some(sha.clone()),
                    workspace_path: Some(Some(ws.to_string_lossy().into_owned())),
                    ..Default::default()
                };
                self.db.update_run(&run.id, patch).await?;
                self.touch(&run.id).await;
                ctx.log("info", format!("workspace ready at base commit {sha}"));
                sha
            }
        };
        let ws = PathBuf::from(
            self.db
                .get_run(&run.id)
                .await?
                .workspace_path
                .context("workspace path missing")?,
        );

        snapshot_config(&ws, &rdir.join("base")).await?;
        let config = load_base_config(&rdir)?;
        std::fs::create_dir_all(rdir.join("artifacts"))?;

        ctx.log("info", "ensuring the agent image");
        let log = |line: String| ctx.log("info", line);
        let spec = ImageSpec {
            workspace: ws.clone(),
            pi_version: settings.pi_version.clone(),
        };
        let image = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(anyhow!(Cancelled)),
            r = runtime.ensure_agent_image(&spec, &log) => r.context("building the agent image")?,
        };
        self.db
            .update_run(
                &run.id,
                RunPatch {
                    image: Some(image.clone()),
                    ..Default::default()
                },
            )
            .await?;
        ctx.log("info", format!("agent image {image}"));

        let allowlist: Vec<String> = settings
            .default_allowlist
            .iter()
            .chain(&repo.settings.allowlist)
            .chain(&config.network_allow)
            .cloned()
            .collect();
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(anyhow!(Cancelled)),
            r = runtime.ensure_run_network(&run.id, &allowlist) => { r.context("starting the run network")?; }
        };
        ctx.log("info", "run network ready");
        Ok(Some(base_sha))
    }

    pub(crate) async fn push(
        &self,
        ctx: &StageCtx,
        cancel: &CancellationToken,
    ) -> Result<Option<String>> {
        let run = self.db.get_run(&ctx.run_id).await?;
        let repo = self.db.get_repo(run.repo_id).await?;
        self.db.start_stage(ctx.stage_id, None).await?;
        self.touch(&run.id).await;
        let ws = PathBuf::from(
            run.workspace_path
                .as_deref()
                .context("the run has no workspace")?,
        );
        let title = run
            .pr_title
            .clone()
            .filter(|t| !t.trim().is_empty())
            .context("the pull request has no title")?;
        let body = run.pr_body.clone().unwrap_or_default();
        let (account, remote_url) = self.push_target(&repo).await?;
        let token = host_token(account.id).await?;
        let auth = GitAuth {
            username: githost::git_username(account.kind).to_owned(),
            token: token.clone(),
        };
        let head = git::head_sha(&ws).await?;

        ctx.log(
            "info",
            format!(
                "pushing {} ({}) to {remote_url}",
                run.branch,
                &head[..head.len().min(10)]
            ),
        );
        tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err(anyhow!(Cancelled)),
            r = git::push(&ws, &remote_url, &run.branch, &auth) => r?,
        };
        ctx.log(
            "info",
            format!(
                "opening the {} against {}",
                pr_noun(account.kind),
                run.base_branch
            ),
        );
        let url = githost::create_pull_request(
            &account,
            &token,
            &remote_url,
            &run.branch,
            &run.base_branch,
            &title,
            &body,
            run.pr_draft,
        )
        .await?;
        ctx.log("info", format!("opened {url}"));
        self.db
            .update_run(
                &run.id,
                RunPatch {
                    pr_url: Some(url),
                    ..Default::default()
                },
            )
            .await?;
        Ok(Some(head))
    }

    /// Account and remote URL a run's PR goes to. Local repos use their recorded remote (else
    /// `origin`), which must belong to a host account.
    async fn push_target(&self, repo: &Repo) -> Result<(HostAccount, String)> {
        let remote_url = match (&repo.remote_url, repo.kind, &repo.local_path) {
            (Some(url), _, _) => url.clone(),
            (None, RepoKind::Local, Some(path)) => git::remote_url(Path::new(path), "origin")
                .await?
                .context("the repository has no `origin` remote to open a pull request against")?,
            _ => bail!("the repository has no remote URL"),
        };
        let accounts = self.db.list_host_accounts().await?;
        if let Some(id) = repo.host_account_id {
            let account = accounts
                .iter()
                .find(|a| a.id == id)
                .context("the repository's host account was deleted")?;
            if !githost::matches_account(account, &remote_url) {
                bail!(
                    "remote {remote_url} does not belong to host account {} ({})",
                    account.label,
                    account.base_url
                );
            }
            return Ok((account.clone(), remote_url));
        }
        let account = accounts
            .into_iter()
            .find(|a| githost::matches_account(a, &remote_url))
            .with_context(|| {
                format!("no host account matches {remote_url}; add one in Settings")
            })?;
        Ok((account, remote_url))
    }

    /// Git HTTPS credentials of a repo's host account, if it has one.
    pub(crate) async fn repo_auth(&self, repo: &Repo) -> Result<Option<GitAuth>> {
        let Some(id) = repo.host_account_id else {
            return Ok(None);
        };
        let account = self.db.get_host_account(id).await?;
        let token = host_token(id).await?;
        Ok(Some(GitAuth {
            username: githost::git_username(account.kind).to_owned(),
            token,
        }))
    }

    /// Delete the run's workspace (worktree or clone) and transient dirs; keeps artifacts.
    pub(crate) async fn remove_workspace(&self, run: &Run) -> Result<()> {
        let rdir = run_dir(&self.data_dir, &run.id);
        for transient in ["pi", "image-src"] {
            let _ = tokio::fs::remove_dir_all(rdir.join(transient)).await;
        }
        let Some(ws) = run.workspace_path.as_deref().map(PathBuf::from) else {
            return Ok(());
        };
        let repo = self.db.get_repo(run.repo_id).await?;
        match (repo.kind, &repo.local_path) {
            (RepoKind::Local, Some(local)) if Path::new(local).exists() => {
                git::remove_worktree(Path::new(local), &ws).await?;
            }
            _ => {
                if ws.exists() {
                    tokio::fs::remove_dir_all(&ws)
                        .await
                        .with_context(|| format!("removing {}", ws.display()))?;
                }
            }
        }
        self.db
            .update_run(
                &run.id,
                RunPatch {
                    workspace_path: Some(None),
                    ..Default::default()
                },
            )
            .await?;
        Ok(())
    }
}

pub(crate) async fn host_token(account_id: Id) -> Result<String> {
    tokio::task::spawn_blocking(move || secrets::get_host_token(account_id))
        .await
        .context("Keychain task panicked")?
}

fn pr_noun(kind: HostKind) -> &'static str {
    match kind {
        HostKind::Github => "pull request",
        HostKind::Gitlab => "merge request",
    }
}

/// Copy `<workspace>/.jobless-developer` (regular files and dirs only) to `<dest>/.jobless-developer`.
async fn snapshot_config(workspace: &Path, dest: &Path) -> Result<()> {
    let (src, dest) = (workspace.join(CONFIG_DIR), dest.to_path_buf());
    tokio::task::spawn_blocking(move || {
        if dest.exists() {
            std::fs::remove_dir_all(&dest)
                .with_context(|| format!("removing {}", dest.display()))?;
        }
        std::fs::create_dir_all(&dest)?;
        if std::fs::symlink_metadata(&src).is_ok_and(|m| m.is_dir()) {
            copy_tree(&src, &dest.join(CONFIG_DIR))?;
        }
        anyhow::Ok(())
    })
    .await?
}

fn copy_tree(src: &Path, dest: &Path) -> Result<()> {
    std::fs::create_dir_all(dest)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let ft = entry.file_type()?;
        let target = dest.join(entry.file_name());
        if ft.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if ft.is_file() {
            std::fs::copy(entry.path(), &target)
                .with_context(|| format!("copying {}", entry.path().display()))?;
        }
    }
    Ok(())
}

/// Extract the tree of `sha` (via `git archive`) into a fresh `dest`.
pub(crate) async fn export_commit(workspace: &Path, sha: &str, dest: &Path) -> Result<()> {
    let out = tokio::process::Command::new("git")
        .current_dir(workspace)
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("LC_ALL", "C")
        .args(["archive", "--format=tar", sha])
        .output()
        .await
        .context("running git archive")?;
    if !out.status.success() {
        bail!(
            "git archive {sha} failed: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let dest = dest.to_path_buf();
    tokio::task::spawn_blocking(move || {
        if dest.exists() {
            std::fs::remove_dir_all(&dest)?;
        }
        std::fs::create_dir_all(&dest)?;
        tar::Archive::new(std::io::Cursor::new(out.stdout))
            .unpack(&dest)
            .context("unpacking git archive")
    })
    .await?
}
