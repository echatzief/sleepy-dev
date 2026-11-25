use rusqlite::Row;

use crate::db::{dec, json_col};
use crate::types::*;

pub(crate) const FEEDBACK_SELECT: &str =
    "SELECT id, run_id, round, target, summary, comments_json, created_at FROM feedback";

pub(crate) fn feedback_row(r: &Row) -> rusqlite::Result<ChangeFeedback> {
    Ok(ChangeFeedback {
        id: r.get(0)?,
        run_id: r.get(1)?,
        round: r.get(2)?,
        target: dec(&r.get::<_, String>(3)?)?,
        summary: r.get(4)?,
        comments: json_col(&r.get::<_, String>(5)?)?,
        created_at: r.get(6)?,
    })
}
