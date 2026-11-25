use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use crate::db::{Database, enc, now, prompt_row};
use crate::types::*;

impl Database {
    /// Newest first.
    pub async fn list_prompt_versions(
        &self,
        role: Role,
        scope: PromptScope,
        repo_id: Option<Id>,
    ) -> Result<Vec<PromptVersion>> {
        self.call(move |c| {
            let mut st = c.prepare(
                "SELECT id, role, scope, repo_id, version, content, created_at FROM prompts
                 WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3 ORDER BY version DESC",
            )?;
            let rows = st.query_map(params![enc(&role), enc(&scope), repo_id], prompt_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn save_prompt(
        &self,
        role: Role,
        scope: PromptScope,
        repo_id: Option<Id>,
        content: String,
    ) -> Result<PromptVersion> {
        self.call(move |c| {
            let tx = c.transaction()?;
            let version: i64 = tx.query_row(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM prompts WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3",
                params![enc(&role), enc(&scope), repo_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO prompts (role, scope, repo_id, version, content, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![enc(&role), enc(&scope), repo_id, version, content, now()],
            )?;
            let id = tx.last_insert_rowid();
            let pv = tx.query_row(
                "SELECT id, role, scope, repo_id, version, content, created_at FROM prompts WHERE id = ?1",
                [id],
                prompt_row,
            )?;
            tx.commit()?;
            Ok(pv)
        })
        .await
    }

    /// Content of the active (latest) version, if any.
    pub async fn latest_prompt(
        &self,
        role: Role,
        scope: PromptScope,
        repo_id: Option<Id>,
    ) -> Result<Option<String>> {
        self.call(move |c| {
            Ok(c.query_row(
                "SELECT content FROM prompts WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3 ORDER BY version DESC LIMIT 1",
                params![enc(&role), enc(&scope), repo_id],
                |r| r.get(0),
            )
            .optional()?)
        })
        .await
    }

    /// Deletes every version of (role, scope, repo). Returns the number of deleted versions.
    pub async fn delete_prompts(
        &self,
        role: Role,
        scope: PromptScope,
        repo_id: Option<Id>,
    ) -> Result<usize> {
        self.call(move |c| {
            Ok(c.execute(
                "DELETE FROM prompts WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3",
                params![enc(&role), enc(&scope), repo_id],
            )?)
        })
        .await
    }
}
