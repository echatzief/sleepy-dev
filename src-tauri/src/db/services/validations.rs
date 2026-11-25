use anyhow::Result;
use rusqlite::params;

use crate::db::{Database, NewValidation, VALIDATION_SELECT, now, validation_row};
use crate::types::*;

impl Database {
    pub async fn insert_validation(
        &self,
        run_id: &str,
        stage_id: Id,
        v: NewValidation,
    ) -> Result<ValidationResult> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            c.execute(
                "INSERT INTO validations (run_id, stage_id, command, source, exit_code, ok, output, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![run_id, stage_id, v.command, v.source, v.exit_code, v.exit_code == 0, v.output, now()],
            )?;
            let id = c.last_insert_rowid();
            Ok(c.query_row(&format!("{VALIDATION_SELECT} WHERE id = ?1"), [id], validation_row)?)
        })
        .await
    }

    pub async fn list_validations(&self, run_id: &str) -> Result<Vec<ValidationResult>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!(
                "{VALIDATION_SELECT} WHERE run_id = ?1 ORDER BY id"
            ))?;
            let rows = st.query_map([run_id], validation_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn stage_validations(&self, stage_id: Id) -> Result<Vec<ValidationResult>> {
        self.call(move |c| {
            let mut st = c.prepare(&format!(
                "{VALIDATION_SELECT} WHERE stage_id = ?1 ORDER BY id"
            ))?;
            let rows = st.query_map([stage_id], validation_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }
}
