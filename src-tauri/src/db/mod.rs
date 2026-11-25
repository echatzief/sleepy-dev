//! SQLite persistence (`<data>/db.sqlite`, WAL). Access is serialized through one connection on a
//! blocking thread (`Database::call` runs closures via `spawn_blocking`). Schema migrations
//! (`migrations/*.sql`) are applied in order and tracked with `PRAGMA user_version`.
//!
//! Tables:
//! - `settings(id=1, json)`                        GlobalSettings (seeded with `default_settings`)
//! - `prompts(id, role, scope, repo_id, version, content, created_at)`
//! - `models_cache(id=1, json, fetched_at)`
//! - `host_accounts(id, kind, label, base_url, api_url, username)`
//! - `repos(id, name, kind, local_path, remote_url, host_account_id, default_branch, settings_json, created_at)`
//! - `runs(id, repo_id, title, prompt, status, base_branch, base_sha, branch, workspace_path, image,
//!         overrides_json, review_pass, pr_title, pr_body, pr_draft, pr_url, error, created_at, updated_at)`
//!   `image` is the run's agent image tag (internal, not part of `Run`).
//! - `stages(id, run_id, kind, iteration, status, model, thinking, start_sha, end_sha, params_json,
//!           input, output, cache_read, cache_write, cost, error, started_at, finished_at)`
//!   `params_json` holds the stage inputs (`StageParams`) so a failed stage can be retried as is.
//! - `events(id, run_id, stage_id, ts, json)`       persisted StageEventBody (no deltas); `id` is the
//!   event's `seq`, allocated in memory (`next_event_seq`) so live-only deltas share the sequence
//! - `plan_versions(id, run_id, version, content, author, feedback, created_at)`
//! - `findings(id, run_id, stage_id, pass, severity, file, line, title, description, status, reason)`
//! - `validations(id, run_id, stage_id, command, source, exit_code, ok, output, created_at)`
//! - `feedback(id, run_id, round, target, summary, comments_json, created_at)`
//!
//! On startup (`recover_interrupted`), stages left `running`/`queued` are marked `failed`
//! ("interrupted") and runs left in a working status become `Failed`, so the UI offers "retry stage".

use std::path::Path;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, anyhow};
use rusqlite::{Connection, params};
use serde::Serialize;
use serde::de::DeserializeOwned;

mod models;
mod services;

pub use models::*;

const MIGRATIONS: &[&str] = &[include_str!("migrations/0001_init.sql")];

/// Current UTC time, RFC 3339 with milliseconds.
pub fn now() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// Serialize a unit enum to its serde string (`RunStatus::AwaitingPlanReview` → `awaiting_plan_review`).
fn enc<T: Serialize>(v: &T) -> String {
    match serde_json::to_value(v) {
        Ok(serde_json::Value::String(s)) => s,
        other => panic!("enum did not serialize to a string: {other:?}"),
    }
}

fn dec<T: DeserializeOwned>(s: &str) -> rusqlite::Result<T> {
    serde_json::from_value(serde_json::Value::String(s.to_owned())).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

fn json_col<T: DeserializeOwned>(s: &str) -> rusqlite::Result<T> {
    serde_json::from_str(s).map_err(|e| {
        rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
    })
}

fn to_json<T: Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).context("serializing to JSON")
}

#[derive(Clone)]
pub struct Database {
    conn: Arc<Mutex<Connection>>,
    /// Last allocated stage event `seq` (persisted events use it as their row id).
    event_seq: Arc<AtomicI64>,
}

impl Database {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).with_context(|| format!("creating {}", dir.display()))?;
        }
        let conn = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mode: String = conn.query_row("PRAGMA journal_mode=WAL", [], |r| r.get(0))?;
        if !mode.eq_ignore_ascii_case("wal") {
            tracing::warn!("SQLite journal mode is {mode}, expected wal");
        }
        Self::init(conn)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(mut conn: Connection) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch("PRAGMA foreign_keys = ON; PRAGMA synchronous = NORMAL;")?;
        let version: i64 = conn.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        for (i, sql) in MIGRATIONS.iter().enumerate().skip(version.max(0) as usize) {
            let tx = conn.transaction()?;
            tx.execute_batch(sql)
                .with_context(|| format!("applying migration {}", i + 1))?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO settings (id, json) VALUES (1, ?1)",
            params![to_json(&default_settings())?],
        )?;
        let event_seq: i64 =
            conn.query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |r| r.get(0))?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
            event_seq: Arc::new(AtomicI64::new(event_seq)),
        })
    }

    /// Allocate the next stage event `seq` (unique and increasing across all stages).
    pub fn next_event_seq(&self) -> i64 {
        self.event_seq.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// The last allocated stage event `seq`.
    pub fn last_event_seq(&self) -> i64 {
        self.event_seq.load(Ordering::SeqCst)
    }

    /// Run `f` with the connection on a blocking thread.
    pub async fn call<R, F>(&self, f: F) -> Result<R>
    where
        R: Send + 'static,
        F: FnOnce(&mut Connection) -> Result<R> + Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || {
            let mut guard = conn
                .lock()
                .map_err(|_| anyhow!("database mutex poisoned"))?;
            f(&mut guard)
        })
        .await
        .context("database task panicked")?
    }
}
