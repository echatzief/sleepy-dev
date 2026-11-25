use rusqlite::Row;

use crate::db::{dec, json_col};
use crate::types::*;

pub(crate) const REPO_SELECT: &str = "SELECT id, name, kind, local_path, remote_url, host_account_id, default_branch, settings_json, created_at FROM repos";

pub(crate) fn repo_row(r: &Row) -> rusqlite::Result<Repo> {
    Ok(Repo {
        id: r.get(0)?,
        name: r.get(1)?,
        kind: dec(&r.get::<_, String>(2)?)?,
        local_path: r.get(3)?,
        remote_url: r.get(4)?,
        host_account_id: r.get(5)?,
        default_branch: r.get(6)?,
        settings: json_col(&r.get::<_, String>(7)?)?,
        created_at: r.get(8)?,
    })
}
