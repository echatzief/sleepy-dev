//! macOS Keychain storage for git host tokens. Service `dev.jobless-developer`,
//! account `host-account-<id>`.

use anyhow::{Context, Result};

const SERVICE: &str = "dev.jobless-developer";

fn entry(account_id: i64) -> Result<keyring::Entry> {
    keyring::Entry::new(SERVICE, &format!("host-account-{account_id}"))
        .with_context(|| format!("opening Keychain entry for host account {account_id}"))
}

pub fn set_host_token(account_id: i64, token: &str) -> Result<()> {
    entry(account_id)?
        .set_password(token)
        .with_context(|| format!("storing token for host account {account_id} in Keychain"))
}

pub fn get_host_token(account_id: i64) -> Result<String> {
    match entry(account_id)?.get_password() {
        Ok(token) => Ok(token),
        Err(keyring::Error::NoEntry) => {
            anyhow::bail!("no token stored in Keychain for host account {account_id}")
        }
        Err(e) => Err(e)
            .with_context(|| format!("reading token for host account {account_id} from Keychain")),
    }
}

/// Missing entries are not an error.
pub fn delete_host_token(account_id: i64) -> Result<()> {
    match entry(account_id)?.delete_credential() {
        Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
        Err(e) => Err(e)
            .with_context(|| format!("deleting token for host account {account_id} from Keychain")),
    }
}
