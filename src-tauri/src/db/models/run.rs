use anyhow::{Result, anyhow};
use rusqlite::{Connection, OptionalExtension, Row};

use crate::db::{dec, json_col};
use crate::types::*;

#[derive(Debug, Clone, Default)]
pub struct RunPatch {
    pub status: Option<RunStatus>,
    pub error: Option<Option<String>>,
    pub branch: Option<String>,
    pub change_type: Option<ChangeType>,
    pub base_sha: Option<String>,
    pub workspace_path: Option<Option<String>>,
    pub image: Option<String>,
    pub review_pass: Option<u32>,
    pub pr_title: Option<String>,
    pub pr_body: Option<String>,
    pub pr_draft: Option<bool>,
    pub pr_url: Option<String>,
}

pub(crate) const RUN_SELECT: &str = "SELECT r.id, r.repo_id, p.name, r.title, r.prompt, r.status, r.base_branch, r.base_sha, r.branch,
        r.workspace_path, r.overrides_json, r.review_pass, r.pr_title, r.pr_body, r.pr_draft, r.pr_url, r.error,
        r.created_at, r.updated_at,
        COALESCE(u.input, 0), COALESCE(u.output, 0), COALESCE(u.cache_read, 0), COALESCE(u.cache_write, 0), COALESCE(u.cost, 0),
        r.change_type
    FROM runs r JOIN repos p ON p.id = r.repo_id
    LEFT JOIN (SELECT run_id, SUM(input) AS input, SUM(output) AS output, SUM(cache_read) AS cache_read,
                      SUM(cache_write) AS cache_write, SUM(cost) AS cost
               FROM stages GROUP BY run_id) u ON u.run_id = r.id";

pub(crate) fn run_row(r: &Row) -> rusqlite::Result<Run> {
    Ok(Run {
        id: r.get(0)?,
        repo_id: r.get(1)?,
        repo_name: r.get(2)?,
        title: r.get(3)?,
        prompt: r.get(4)?,
        status: dec(&r.get::<_, String>(5)?)?,
        base_branch: r.get(6)?,
        base_sha: r.get(7)?,
        branch: r.get(8)?,
        change_type: dec(&r.get::<_, String>(24)?)?,
        workspace_path: r.get(9)?,
        overrides: json_col(&r.get::<_, String>(10)?)?,
        review_pass: r.get(11)?,
        pr_title: r.get(12)?,
        pr_body: r.get(13)?,
        pr_draft: r.get(14)?,
        pr_url: r.get(15)?,
        error: r.get(16)?,
        created_at: r.get(17)?,
        updated_at: r.get(18)?,
        usage: Usage {
            input: r.get::<_, i64>(19)?.max(0) as u64,
            output: r.get::<_, i64>(20)?.max(0) as u64,
            cache_read: r.get::<_, i64>(21)?.max(0) as u64,
            cache_write: r.get::<_, i64>(22)?.max(0) as u64,
            cost: r.get(23)?,
        },
    })
}

pub(crate) fn get_run(c: &Connection, id: &str) -> Result<Run> {
    c.query_row(&format!("{RUN_SELECT} WHERE r.id = ?1"), [id], run_row)
        .optional()?
        .ok_or_else(|| anyhow!("run {id} not found"))
}
