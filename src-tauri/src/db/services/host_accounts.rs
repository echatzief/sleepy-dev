use anyhow::{Result, anyhow};
use rusqlite::{OptionalExtension, params};

use crate::db::{Database, account_row, enc};
use crate::types::*;

impl Database {
    pub async fn list_host_accounts(&self) -> Result<Vec<HostAccount>> {
        self.call(|c| {
            let mut st =
                c.prepare("SELECT id, kind, label, base_url, api_url, username FROM host_accounts ORDER BY label, id")?;
            let rows = st.query_map([], account_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn get_host_account(&self, id: Id) -> Result<HostAccount> {
        self.call(move |c| {
            c.query_row("SELECT id, kind, label, base_url, api_url, username FROM host_accounts WHERE id = ?1", [id], account_row)
                .optional()?
                .ok_or_else(|| anyhow!("host account {id} not found"))
        })
        .await
    }

    /// Insert when `account.id` is 0, else update. Returns the stored account.
    pub async fn upsert_host_account(&self, account: HostAccount) -> Result<HostAccount> {
        self.call(move |c| {
            let id = if account.id == 0 {
                c.execute(
                    "INSERT INTO host_accounts (kind, label, base_url, api_url, username) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![enc(&account.kind), account.label, account.base_url, account.api_url, account.username],
                )?;
                c.last_insert_rowid()
            } else {
                let n = c.execute(
                    "UPDATE host_accounts SET kind = ?2, label = ?3, base_url = ?4, api_url = ?5, username = ?6 WHERE id = ?1",
                    params![account.id, enc(&account.kind), account.label, account.base_url, account.api_url, account.username],
                )?;
                if n == 0 {
                    anyhow::bail!("host account {} not found", account.id);
                }
                account.id
            };
            Ok(HostAccount { id, ..account })
        })
        .await
    }

    pub async fn delete_host_account(&self, id: Id) -> Result<()> {
        self.call(move |c| {
            c.execute("DELETE FROM host_accounts WHERE id = ?1", [id])?;
            Ok(())
        })
        .await
    }
}
