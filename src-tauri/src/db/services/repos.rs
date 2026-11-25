use anyhow::{Result, anyhow};
use rusqlite::{OptionalExtension, params};

use crate::db::{Database, REPO_SELECT, enc, now, repo_row, to_json};
use crate::types::*;

impl Database {
    pub async fn list_repos(&self) -> Result<Vec<Repo>> {
        self.call(|c| {
            let mut st = c.prepare(&format!("{REPO_SELECT} ORDER BY name COLLATE NOCASE, id"))?;
            let rows = st.query_map([], repo_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn get_repo(&self, id: Id) -> Result<Repo> {
        self.call(move |c| {
            c.query_row(&format!("{REPO_SELECT} WHERE id = ?1"), [id], repo_row)
                .optional()?
                .ok_or_else(|| anyhow!("repo {id} not found"))
        })
        .await
    }

    /// `repo.id` and `repo.created_at` are assigned.
    pub async fn insert_repo(&self, repo: Repo) -> Result<Repo> {
        let settings = to_json(&repo.settings)?;
        self.call(move |c| {
            let created_at = now();
            c.execute(
                "INSERT INTO repos (name, kind, local_path, remote_url, host_account_id, default_branch, settings_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    repo.name,
                    enc(&repo.kind),
                    repo.local_path,
                    repo.remote_url,
                    repo.host_account_id,
                    repo.default_branch,
                    settings,
                    created_at
                ],
            )?;
            Ok(Repo { id: c.last_insert_rowid(), created_at, ..repo })
        })
        .await
    }

    pub async fn update_repo_settings(&self, id: Id, settings: &RepoSettings) -> Result<Repo> {
        let json = to_json(settings)?;
        self.call(move |c| {
            if c.execute(
                "UPDATE repos SET settings_json = ?2 WHERE id = ?1",
                params![id, json],
            )? == 0
            {
                anyhow::bail!("repo {id} not found");
            }
            Ok(c.query_row(&format!("{REPO_SELECT} WHERE id = ?1"), [id], repo_row)?)
        })
        .await
    }

    pub async fn update_repo_host_account(
        &self,
        id: Id,
        host_account_id: Option<Id>,
    ) -> Result<Repo> {
        self.call(move |c| {
            if c.execute(
                "UPDATE repos SET host_account_id = ?2 WHERE id = ?1",
                params![id, host_account_id],
            )? == 0
            {
                anyhow::bail!("repo {id} not found");
            }
            Ok(c.query_row(&format!("{REPO_SELECT} WHERE id = ?1"), [id], repo_row)?)
        })
        .await
    }

    /// Deletes the repo and (cascading) its runs and prompts.
    pub async fn delete_repo(&self, id: Id) -> Result<()> {
        self.call(move |c| {
            c.execute("DELETE FROM repos WHERE id = ?1", [id])?;
            Ok(())
        })
        .await
    }
}
