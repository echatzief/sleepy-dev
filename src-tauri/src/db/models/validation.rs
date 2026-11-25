use rusqlite::Row;

use crate::types::*;

/// New validation result.
#[derive(Debug, Clone)]
pub struct NewValidation {
    pub command: String,
    pub source: String,
    pub exit_code: i64,
    pub output: String,
}

pub(crate) const VALIDATION_SELECT: &str = "SELECT id, run_id, stage_id, command, source, exit_code, ok, output, created_at FROM validations";

pub(crate) fn validation_row(r: &Row) -> rusqlite::Result<ValidationResult> {
    Ok(ValidationResult {
        id: r.get(0)?,
        run_id: r.get(1)?,
        stage_id: r.get(2)?,
        command: r.get(3)?,
        source: r.get(4)?,
        exit_code: r.get(5)?,
        ok: r.get(6)?,
        output: r.get(7)?,
        created_at: r.get(8)?,
    })
}
