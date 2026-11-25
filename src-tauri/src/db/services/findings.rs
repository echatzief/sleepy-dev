use anyhow::Result;
use rusqlite::params;

use crate::db::{Database, FINDING_SELECT, NewFinding, enc, finding_row};
use crate::types::*;

impl Database {
    pub async fn insert_findings(
        &self,
        run_id: &str,
        stage_id: Id,
        pass: u32,
        findings: Vec<NewFinding>,
    ) -> Result<()> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            {
                let mut st = tx.prepare(
                    "INSERT INTO findings (run_id, stage_id, pass, severity, file, line, title, description, status, reason)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )?;
                for f in findings {
                    st.execute(params![
                        run_id,
                        stage_id,
                        pass,
                        enc(&f.severity),
                        f.file,
                        f.line,
                        f.title,
                        f.description,
                        enc(&f.status),
                        f.reason
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn list_findings(&self, run_id: &str) -> Result<Vec<Finding>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{FINDING_SELECT} WHERE run_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([run_id], finding_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn stage_findings(&self, stage_id: Id) -> Result<Vec<Finding>> {
        self.call(move |c| {
            let mut st = c.prepare(&format!("{FINDING_SELECT} WHERE stage_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([stage_id], finding_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }
}
