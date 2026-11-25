use anyhow::{Result, anyhow};
use rusqlite::{OptionalExtension, params};

use crate::db::{Database, FEEDBACK_SELECT, enc, feedback_row, now, to_json};
use crate::types::*;

impl Database {
    pub async fn insert_feedback(
        &self,
        run_id: &str,
        input: &ChangeFeedbackInput,
    ) -> Result<ChangeFeedback> {
        let run_id = run_id.to_owned();
        let input = input.clone();
        let comments = to_json(&input.comments)?;
        self.call(move |c| {
            let tx = c.transaction()?;
            let round: i64 =
                tx.query_row("SELECT COALESCE(MAX(round), 0) + 1 FROM feedback WHERE run_id = ?1", [&run_id], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO feedback (run_id, round, target, summary, comments_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![run_id, round, enc(&input.target), input.summary, comments, now()],
            )?;
            let id = tx.last_insert_rowid();
            let fb = tx.query_row(&format!("{FEEDBACK_SELECT} WHERE id = ?1"), [id], feedback_row)?;
            tx.commit()?;
            Ok(fb)
        })
        .await
    }

    pub async fn get_feedback(&self, id: Id) -> Result<ChangeFeedback> {
        self.call(move |c| {
            c.query_row(
                &format!("{FEEDBACK_SELECT} WHERE id = ?1"),
                [id],
                feedback_row,
            )
            .optional()?
            .ok_or_else(|| anyhow!("feedback {id} not found"))
        })
        .await
    }

    /// Oldest first.
    pub async fn list_feedback(&self, run_id: &str) -> Result<Vec<ChangeFeedback>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!(
                "{FEEDBACK_SELECT} WHERE run_id = ?1 ORDER BY round"
            ))?;
            let rows = st.query_map([run_id], feedback_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }
}
