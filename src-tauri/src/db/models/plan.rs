use rusqlite::Row;

use crate::db::dec;
use crate::types::*;

pub(crate) const PLAN_SELECT: &str =
    "SELECT id, run_id, version, content, author, feedback, created_at FROM plan_versions";

pub(crate) fn plan_row(r: &Row) -> rusqlite::Result<PlanVersion> {
    Ok(PlanVersion {
        id: r.get(0)?,
        run_id: r.get(1)?,
        version: r.get(2)?,
        content: r.get(3)?,
        author: dec(&r.get::<_, String>(4)?)?,
        feedback: r.get(5)?,
        created_at: r.get(6)?,
    })
}
