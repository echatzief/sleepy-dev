use rusqlite::Row;

use crate::db::dec;
use crate::types::*;

/// New finding parsed from a reviewer artifact.
#[derive(Debug, Clone, PartialEq)]
pub struct NewFinding {
    pub severity: Severity,
    pub file: Option<String>,
    pub line: Option<u32>,
    pub title: String,
    pub description: String,
    pub status: FindingStatus,
    pub reason: Option<String>,
}

pub(crate) const FINDING_SELECT: &str = "SELECT id, run_id, stage_id, pass, severity, file, line, title, description, status, reason FROM findings";

pub(crate) fn finding_row(r: &Row) -> rusqlite::Result<Finding> {
    Ok(Finding {
        id: r.get(0)?,
        run_id: r.get(1)?,
        stage_id: r.get(2)?,
        pass: r.get(3)?,
        severity: dec(&r.get::<_, String>(4)?)?,
        file: r.get(5)?,
        line: r.get(6)?,
        title: r.get(7)?,
        description: r.get(8)?,
        status: dec(&r.get::<_, String>(9)?)?,
        reason: r.get(10)?,
    })
}
