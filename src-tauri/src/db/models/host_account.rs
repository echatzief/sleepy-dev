use rusqlite::Row;

use crate::db::dec;
use crate::types::*;

pub(crate) fn account_row(r: &Row) -> rusqlite::Result<HostAccount> {
    Ok(HostAccount {
        id: r.get(0)?,
        kind: dec(&r.get::<_, String>(1)?)?,
        label: r.get(2)?,
        base_url: r.get(3)?,
        api_url: r.get(4)?,
        username: r.get(5)?,
    })
}
