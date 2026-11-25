use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use tauri::State;

use crate::git::host as githost;
use crate::git::{self, GitAuth};
use crate::pipeline::{self, host_token, rules};
use crate::state::AppState;
use crate::types::*;

use super::settings::{clean_list, validate_resources, validate_role_model};
use super::{CmdResult, err};

#[tauri::command]
pub async fn list_repos(state: State<'_, AppState>) -> CmdResult<Vec<Repo>> {
    state.db.list_repos().await.map_err(err)
}

/// Local: must be a git work tree (else error). Remote: needs a matching host account.
#[tauri::command]
pub async fn add_repo(state: State<'_, AppState>, input: AddRepoInput) -> CmdResult<Repo> {
    state.add_repo(input).await.map_err(err)
}

#[tauri::command]
pub async fn update_repo_settings(
    state: State<'_, AppState>,
    id: Id,
    settings: RepoSettings,
) -> CmdResult<Repo> {
    state.update_repo_settings(id, settings).await.map_err(err)
}

/// Remote repos need an account matching the remote URL; local repos may have none (a chosen one
/// must match the remote URL when there is one).
#[tauri::command]
pub async fn update_repo_host_account(
    state: State<'_, AppState>,
    id: Id,
    host_account_id: Option<Id>,
) -> CmdResult<Repo> {
    state
        .update_repo_host_account(id, host_account_id)
        .await
        .map_err(err)
}

#[tauri::command]
pub async fn delete_repo(state: State<'_, AppState>, id: Id) -> CmdResult<()> {
    state.delete_repo(id).await.map_err(err)
}

#[tauri::command]
pub async fn list_branches(state: State<'_, AppState>, repo_id: Id) -> CmdResult<BranchList> {
    state.list_branches(repo_id).await.map_err(err)
}

impl AppState {
    pub async fn add_repo(&self, input: AddRepoInput) -> Result<Repo> {
        let accounts = self.db.list_host_accounts().await?;
        let existing = self.db.list_repos().await?;
        let chosen = match input.host_account_id {
            Some(id) => Some(
                accounts
                    .iter()
                    .find(|a| a.id == id)
                    .cloned()
                    .with_context(|| format!("host account {id} not found"))?,
            ),
            None => None,
        };
        let repo = match input.kind {
            RepoKind::Local => {
                let path = input
                    .local_path
                    .as_deref()
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    .context("pick a local folder")?;
                let root = git::repo_root(Path::new(path)).await?;
                let root = root.canonicalize().unwrap_or(root);
                let root_str = root.to_string_lossy().into_owned();
                if existing
                    .iter()
                    .any(|r| r.local_path.as_deref() == Some(root_str.as_str()))
                {
                    bail!("{root_str} is already added");
                }
                let remote_url = git::remote_url(&root, "origin").await?;
                let account = match (chosen, &remote_url) {
                    (Some(a), _) => Some(a),
                    (None, Some(url)) => accounts
                        .iter()
                        .find(|a| githost::matches_account(a, url))
                        .cloned(),
                    (None, None) => None,
                };
                let branches = git::branches(&root).await?;
                Repo {
                    id: 0,
                    name: repo_name(input.name.as_deref(), || {
                        root.file_name().map(|n| n.to_string_lossy().into_owned())
                    }),
                    kind: RepoKind::Local,
                    local_path: Some(root_str),
                    remote_url,
                    host_account_id: account.map(|a| a.id),
                    default_branch: branches.default_branch,
                    settings: RepoSettings::default(),
                    created_at: String::new(),
                }
            }
            RepoKind::Remote => {
                let url = input
                    .remote_url
                    .as_deref()
                    .map(str::trim)
                    .filter(|u| !u.is_empty())
                    .context("enter the repository URL")?;
                let parsed = git::parse_remote_url(url)
                    .with_context(|| format!("unsupported repository URL: {url}"))?;
                if existing
                    .iter()
                    .any(|r| r.kind == RepoKind::Remote && r.remote_url.as_deref() == Some(url))
                {
                    bail!("{url} is already added");
                }
                let account = match chosen.or_else(|| {
                    accounts
                        .iter()
                        .find(|a| githost::matches_account(a, url))
                        .cloned()
                }) {
                    Some(a) => {
                        if !githost::matches_account(&a, url) {
                            bail!(
                                "{url} does not belong to host account {} ({})",
                                a.label,
                                a.base_url
                            );
                        }
                        Some(a)
                    }
                    // SSH remotes clone over the user's SSH keys; a host account is only needed to
                    // open PRs and can be added later. HTTP(S) remotes need a token now.
                    None if git::is_ssh_like(url) => None,
                    None => bail!("no host account for {}; add one first", parsed.host),
                };
                let auth = match &account {
                    Some(a) => Some(git_auth(a).await?),
                    None => None,
                };
                let branches = git::remote_branches(url, auth.as_ref()).await?;
                Repo {
                    id: 0,
                    name: repo_name(input.name.as_deref(), || {
                        parsed.path.rsplit('/').next().map(str::to_owned)
                    }),
                    kind: RepoKind::Remote,
                    local_path: None,
                    remote_url: Some(url.to_owned()),
                    host_account_id: account.map(|a| a.id),
                    default_branch: branches.default_branch,
                    settings: RepoSettings::default(),
                    created_at: String::new(),
                }
            }
        };
        self.db.insert_repo(repo).await
    }

    pub async fn update_repo_settings(&self, id: Id, mut settings: RepoSettings) -> Result<Repo> {
        if let Some(p) = settings.branch_pattern.as_deref().map(str::trim) {
            if p.is_empty() {
                settings.branch_pattern = None;
            } else {
                rules::validate_branch_pattern(p)?;
                settings.branch_pattern = Some(p.to_owned());
            }
        }
        if let Some(n) = settings.review_max_passes {
            pipeline::validate_max_passes(n)?;
        }
        if let Some(r) = &settings.resources {
            validate_resources(r)?;
        }
        for role in [
            &settings.roles.planner,
            &settings.roles.implementer,
            &settings.roles.reviewer,
            &settings.roles.pr_writer,
        ]
        .into_iter()
        .flatten()
        {
            validate_role_model(role)?;
        }
        settings.validation_commands = clean_list(settings.validation_commands);
        settings.allowlist = clean_list(settings.allowlist);
        self.db.update_repo_settings(id, &settings).await
    }

    pub async fn update_repo_host_account(
        &self,
        id: Id,
        host_account_id: Option<Id>,
    ) -> Result<Repo> {
        let repo = self.db.get_repo(id).await?;
        let account = match host_account_id {
            Some(account_id) => Some(self.db.get_host_account(account_id).await?),
            None => None,
        };
        match (repo.kind, &account, repo.remote_url.as_deref()) {
            (RepoKind::Remote, None, Some(url)) if !git::is_ssh_like(url) => {
                bail!("this remote repo needs a host account")
            }
            (RepoKind::Remote, None, None) => bail!("remote repo has no URL"),
            (RepoKind::Remote, Some(_), None) => bail!("remote repo has no URL"),
            (_, Some(a), Some(url)) if !githost::matches_account(a, url) => {
                bail!(
                    "{url} does not belong to host account {} ({})",
                    a.label,
                    a.base_url
                )
            }
            _ => {}
        }
        self.db.update_repo_host_account(id, host_account_id).await
    }

    /// Refuses while any of the repo's runs is in progress; otherwise removes the runs' workspaces,
    /// run dirs and networks, then the repo with its runs and prompts.
    pub async fn delete_repo(&self, id: Id) -> Result<()> {
        self.db.get_repo(id).await?;
        let runs = self.db.runs_for_repo(id).await?;
        if let Some(run) = runs.iter().find(|r| {
            !matches!(
                r.status,
                RunStatus::Completed | RunStatus::Failed | RunStatus::Abandoned
            )
        }) {
            bail!(
                "run \"{}\" is {}; abandon it first",
                run.title,
                rules::status_label(run.status)
            );
        }
        for run in &runs {
            self.orchestrator.purge_run_files(run).await?;
        }
        self.db.delete_repo(id).await
    }

    pub async fn list_branches(&self, repo_id: Id) -> Result<BranchList> {
        let repo = self.db.get_repo(repo_id).await?;
        match repo.kind {
            RepoKind::Local => {
                git::branches(&PathBuf::from(
                    repo.local_path.context("local repo has no path")?,
                ))
                .await
            }
            RepoKind::Remote => {
                let url = repo
                    .remote_url
                    .as_deref()
                    .context("remote repo has no URL")?;
                let auth = match repo.host_account_id {
                    Some(id) => Some(git_auth(&self.db.get_host_account(id).await?).await?),
                    None => None,
                };
                git::remote_branches(url, auth.as_ref()).await
            }
        }
    }
}

fn repo_name(explicit: Option<&str>, derive: impl FnOnce() -> Option<String>) -> String {
    explicit
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .or_else(derive)
        .map(|n| n.trim_end_matches(".git").to_owned())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "repository".to_owned())
}

async fn git_auth(account: &HostAccount) -> Result<GitAuth> {
    Ok(GitAuth {
        username: githost::git_username(account.kind).to_owned(),
        token: host_token(account.id).await?,
    })
}
