use anyhow::Result;
use rusqlite::{OptionalExtension, params};

use crate::db::{Database, PLAN_SELECT, enc, now, plan_row};
use crate::types::*;

impl Database {
    pub async fn insert_plan_version(
        &self,
        run_id: &str,
        content: String,
        author: PlanAuthor,
        feedback: Option<String>,
    ) -> Result<PlanVersion> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            let version: i64 =
                tx.query_row("SELECT COALESCE(MAX(version), 0) + 1 FROM plan_versions WHERE run_id = ?1", [&run_id], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO plan_versions (run_id, version, content, author, feedback, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![run_id, version, content, enc(&author), feedback, now()],
            )?;
            let id = tx.last_insert_rowid();
            let pv = tx.query_row(&format!("{PLAN_SELECT} WHERE id = ?1"), [id], plan_row)?;
            tx.commit()?;
            Ok(pv)
        })
        .await
    }

    /// Oldest first.
    pub async fn list_plan_versions(&self, run_id: &str) -> Result<Vec<PlanVersion>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{PLAN_SELECT} WHERE run_id = ?1 ORDER BY version"))?;
            let rows = st.query_map([run_id], plan_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn latest_plan(&self, run_id: &str) -> Result<Option<PlanVersion>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            Ok(c.query_row(
                &format!("{PLAN_SELECT} WHERE run_id = ?1 ORDER BY version DESC LIMIT 1"),
                [run_id],
                plan_row,
            )
            .optional()?)
        })
        .await
    }
}
