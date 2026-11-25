use rusqlite::Row;

use crate::db::dec;
use crate::types::*;

pub(crate) fn prompt_row(r: &Row) -> rusqlite::Result<PromptVersion> {
    Ok(PromptVersion {
        id: r.get(0)?,
        role: dec(&r.get::<_, String>(1)?)?,
        scope: dec(&r.get::<_, String>(2)?)?,
        repo_id: r.get(3)?,
        version: r.get(4)?,
        content: r.get(5)?,
        created_at: r.get(6)?,
    })
}
