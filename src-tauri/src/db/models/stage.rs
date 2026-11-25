use anyhow::{Result, anyhow};
use rusqlite::{Connection, OptionalExtension, Row};
use serde::Serialize;

use crate::db::dec;
use crate::types::*;

/// Inputs of a stage, stored with it so retry re-runs it identically.
#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageParams {
    /// Plan feedback that triggered a planner revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_feedback: Option<String>,
    /// Change-review feedback round (`feedback.id`) that triggered a planner/implementer stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_feedback_id: Option<Id>,
}

pub(crate) const STAGE_SELECT: &str =
    "SELECT id, run_id, kind, iteration, status, model, thinking, start_sha, end_sha,
        input, output, cache_read, cache_write, cost, error, started_at, finished_at FROM stages";

pub(crate) fn stage_row(r: &Row) -> rusqlite::Result<Stage> {
    Ok(Stage {
        id: r.get(0)?,
        run_id: r.get(1)?,
        kind: dec(&r.get::<_, String>(2)?)?,
        iteration: r.get(3)?,
        status: dec(&r.get::<_, String>(4)?)?,
        model: r.get(5)?,
        thinking: r.get(6)?,
        start_sha: r.get(7)?,
        end_sha: r.get(8)?,
        usage: Usage {
            input: r.get::<_, i64>(9)?.max(0) as u64,
            output: r.get::<_, i64>(10)?.max(0) as u64,
            cache_read: r.get::<_, i64>(11)?.max(0) as u64,
            cache_write: r.get::<_, i64>(12)?.max(0) as u64,
            cost: r.get(13)?,
        },
        error: r.get(14)?,
        started_at: r.get(15)?,
        finished_at: r.get(16)?,
    })
}

pub(crate) fn get_stage(c: &Connection, id: Id) -> Result<Stage> {
    c.query_row(&format!("{STAGE_SELECT} WHERE id = ?1"), [id], stage_row)
        .optional()?
        .ok_or_else(|| anyhow!("stage {id} not found"))
}
