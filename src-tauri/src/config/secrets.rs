//! Host access tokens are stored in a plaintext JSON file in the app data dir
//! (`secrets.json`), keyed `host-account-{id}`. This trades the OS keychain's
//! at-rest encryption for portable, inspectable, backup-able secrets: the file
//! can be copied between machines alongside the rest of the data dir.
//!
//! The file is written atomically (temp file + rename) so a crash or racing
//! write can never truncate it and lose every token at once. It is created with
//! `0600` permissions so only the owning user can read it.

use std::collections::BTreeMap;
use std::io::ErrorKind;
use std::path::PathBuf;

use anyhow::{Context, Result};

use crate::state::paths;

type Store = BTreeMap<String, String>;

fn path() -> PathBuf {
    paths::data_dir().join("secrets.json")
}

fn key(account_id: i64) -> String {
    format!("host-account-{account_id}")
}

fn load() -> Result<Store> {
    let path = path();
    match std::fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .with_context(|| format!("parsing secrets file {}", path.display())),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(Store::new()),
        Err(e) => Err(e).with_context(|| format!("reading secrets file {}", path.display())),
    }
}

/// Atomically persists the store: write a sibling temp file with `0600` perms,
/// flush it, then rename it over the real file (atomic on the same filesystem).
fn store(map: &Store) -> Result<()> {
    let path = path();
    let dir = path
        .parent()
        .expect("secrets path always has a parent (the data dir)");
    std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
    let json = serde_json::to_vec_pretty(map).context("serializing secrets")?;

    let tmp = path.with_extension("json.tmp");
    write_private(&tmp, &json).with_context(|| format!("writing {}", tmp.display()))?;
    std::fs::rename(&tmp, &path).with_context(|| {
        let _ = std::fs::remove_file(&tmp);
        format!("replacing {}", path.display())
    })?;
    Ok(())
}

#[cfg(unix)]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;

    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

#[cfg(not(unix))]
fn write_private(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;

    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(path)?;
    f.write_all(bytes)?;
    f.sync_all()
}

pub fn set_host_token(account_id: i64, token: &str) -> Result<()> {
    let mut map = load()?;
    map.insert(key(account_id), token.to_owned());
    store(&map).with_context(|| format!("storing token for host account {account_id}"))
}

pub fn get_host_token(account_id: i64) -> Result<String> {
    load()?
        .remove(&key(account_id))
        .ok_or_else(|| anyhow::anyhow!("no token stored for host account {account_id}"))
}

pub fn delete_host_token(account_id: i64) -> Result<()> {
    let mut map = load()?;
    if map.remove(&key(account_id)).is_some() {
        store(&map).with_context(|| format!("deleting token for host account {account_id}"))?;
    }
    Ok(())
}
