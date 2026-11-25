use anyhow::{Context, Result};
use rusqlite::params;

use crate::db::{Database, STAGE_SELECT, StageParams, enc, get_stage, now, stage_row, to_json};
use crate::types::*;

impl Database {
    /// New `queued` stage.
    pub async fn insert_stage(
        &self,
        run_id: &str,
        kind: StageKind,
        iteration: u32,
        model: Option<RoleModel>,
        params: &StageParams,
    ) -> Result<Stage> {
        let run_id = run_id.to_owned();
        let params = to_json(params)?;
        self.call(move |c| {
            c.execute(
                "INSERT INTO stages (run_id, kind, iteration, status, model, thinking, params_json)
                 VALUES (?1, ?2, ?3, 'queued', ?4, ?5, ?6)",
                params![
                    run_id,
                    enc(&kind),
                    iteration,
                    model.as_ref().map(|m| m.model.clone()),
                    model.as_ref().map(|m| m.thinking.clone()),
                    params
                ],
            )?;
            get_stage(c, c.last_insert_rowid())
        })
        .await
    }

    pub async fn get_stage(&self, id: Id) -> Result<Stage> {
        self.call(move |c| get_stage(c, id)).await
    }

    pub async fn stage_params(&self, id: Id) -> Result<StageParams> {
        self.call(move |c| {
            let json: String =
                c.query_row("SELECT params_json FROM stages WHERE id = ?1", [id], |r| {
                    r.get(0)
                })?;
            serde_json::from_str(&json).context("parsing stage params")
        })
        .await
    }

    /// Oldest first.
    pub async fn list_stages(&self, run_id: &str) -> Result<Vec<Stage>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{STAGE_SELECT} WHERE run_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([run_id], stage_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    /// `queued` → `running`.
    pub async fn start_stage(&self, id: Id, start_sha: Option<String>) -> Result<Stage> {
        self.call(move |c| {
            c.execute(
                "UPDATE stages SET status = 'running', start_sha = ?2, started_at = ?3 WHERE id = ?1",
                params![id, start_sha, now()],
            )?;
            get_stage(c, id)
        })
        .await
    }

    pub async fn set_stage_usage(&self, id: Id, usage: &Usage) -> Result<()> {
        let u = usage.clone();
        self.call(move |c| {
            c.execute(
                "UPDATE stages SET input = ?2, output = ?3, cache_read = ?4, cache_write = ?5, cost = ?6 WHERE id = ?1",
                params![id, u.input as i64, u.output as i64, u.cache_read as i64, u.cache_write as i64, u.cost],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn finish_stage(
        &self,
        id: Id,
        status: StageStatus,
        end_sha: Option<String>,
        error: Option<String>,
    ) -> Result<Stage> {
        self.call(move |c| {
            c.execute(
                "UPDATE stages SET status = ?2, end_sha = ?3, error = ?4, finished_at = ?5,
                    started_at = COALESCE(started_at, ?5) WHERE id = ?1",
                params![id, enc(&status), end_sha, error, now()],
            )?;
            get_stage(c, id)
        })
        .await
    }
}
