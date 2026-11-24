//! macOS Keychain storage for git host tokens. Service `dev.jobless-developer`,
//! account `host-account-<id>`.

use anyhow::Result;

pub fn set_host_token(account_id: i64, token: &str) -> Result<()> {
    todo!()
}

pub fn get_host_token(account_id: i64) -> Result<String> {
    todo!()
}

/// Missing entries are not an error.
pub fn delete_host_token(account_id: i64) -> Result<()> {
    todo!()
}
