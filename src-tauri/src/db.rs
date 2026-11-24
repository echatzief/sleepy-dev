//! SQLite persistence (`<data>/db.sqlite`, WAL). Access is serialized through one connection on a
//! blocking thread (`Db::call` runs closures via `spawn_blocking`). Schema migrations are applied in
//! order and tracked with `PRAGMA user_version`.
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
use rusqlite::types::Value as SqlValue;
use rusqlite::{Connection, OptionalExtension, Row, params, params_from_iter};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::types::*;

/// Inputs of a stage, stored with it so retry re-runs it identically.
#[derive(Debug, Clone, Default, PartialEq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageParams {
    /// Plan feedback that triggered a planner revision.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_feedback: Option<String>,
    /// Change-review feedback round (`feedback.id`) that triggered a planner/implementer stage.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub change_feedback_id: Option<Id>,
}

/// Partial update of a run row. `None` fields are left untouched.
#[derive(Debug, Clone, Default)]
pub struct RunPatch {
    pub status: Option<RunStatus>,
    pub error: Option<Option<String>>,
    pub base_sha: Option<String>,
    pub workspace_path: Option<Option<String>>,
    pub image: Option<String>,
    pub review_pass: Option<u32>,
    pub pr_title: Option<String>,
    pub pr_body: Option<String>,
    pub pr_draft: Option<bool>,
    pub pr_url: Option<String>,
}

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

/// New validation result.
#[derive(Debug, Clone)]
pub struct NewValidation {
    pub command: String,
    pub source: String,
    pub exit_code: i64,
    pub output: String,
}

/// Default global settings (seeded on first start).
pub fn default_settings() -> GlobalSettings {
    let strong = RoleModel { model: "anthropic/claude-opus-5-5".into(), thinking: "high".into() };
    GlobalSettings {
        roles: RoleModels {
            planner: strong.clone(),
            implementer: strong.clone(),
            reviewer: strong,
            pr_writer: RoleModel { model: "anthropic/claude-haiku-5-5".into(), thinking: "low".into() },
        },
        max_concurrent_containers: 4,
        review_max_passes: 3,
        resources: Resources { cpus: 4.0, memory_mb: 8192 },
        pi_version: "1.6.0".into(),
        default_allowlist: [
            "api.anthropic.com",
            "platform.claude.com",
            "console.anthropic.com",
            "claude.ai",
            "registry.npmjs.org",
            "registry.yarnpkg.com",
            "crates.io",
            "index.crates.io",
            "static.crates.io",
            "static.rust-lang.org",
            "pypi.org",
            "files.pythonhosted.org",
            "proxy.golang.org",
            "sum.golang.org",
            "github.com",
            "codeload.github.com",
            "objects.githubusercontent.com",
            "rubygems.org",
            "repo.maven.apache.org",
            "repo1.maven.org",
            "dl-cdn.alpinelinux.org",
            "deb.debian.org",
        ]
        .map(String::from)
        .to_vec(),
        branch_pattern: "jobless-developer/{id}-{slug}".into(),
    }
}

const MIGRATIONS: &[&str] = &[r#"
CREATE TABLE settings (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    json TEXT NOT NULL
);
CREATE TABLE models_cache (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    json TEXT NOT NULL,
    fetched_at TEXT NOT NULL
);
CREATE TABLE host_accounts (
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL,
    label TEXT NOT NULL,
    base_url TEXT NOT NULL,
    api_url TEXT NOT NULL,
    username TEXT NOT NULL
);
CREATE TABLE repos (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    local_path TEXT,
    remote_url TEXT,
    host_account_id INTEGER REFERENCES host_accounts(id) ON DELETE SET NULL,
    default_branch TEXT NOT NULL,
    settings_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE TABLE prompts (
    id INTEGER PRIMARY KEY,
    role TEXT NOT NULL,
    scope TEXT NOT NULL,
    repo_id INTEGER REFERENCES repos(id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    content TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX prompts_lookup ON prompts(role, scope, repo_id, version);
CREATE TABLE runs (
    id TEXT PRIMARY KEY,
    repo_id INTEGER NOT NULL REFERENCES repos(id) ON DELETE CASCADE,
    title TEXT NOT NULL,
    prompt TEXT NOT NULL,
    status TEXT NOT NULL,
    base_branch TEXT NOT NULL,
    base_sha TEXT,
    branch TEXT NOT NULL,
    workspace_path TEXT,
    image TEXT,
    overrides_json TEXT NOT NULL,
    review_pass INTEGER NOT NULL DEFAULT 0,
    pr_title TEXT,
    pr_body TEXT,
    pr_draft INTEGER NOT NULL DEFAULT 0,
    pr_url TEXT,
    error TEXT,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL
);
CREATE TABLE stages (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    iteration INTEGER NOT NULL,
    status TEXT NOT NULL,
    model TEXT,
    thinking TEXT,
    start_sha TEXT,
    end_sha TEXT,
    params_json TEXT NOT NULL DEFAULT '{}',
    input INTEGER NOT NULL DEFAULT 0,
    output INTEGER NOT NULL DEFAULT 0,
    cache_read INTEGER NOT NULL DEFAULT 0,
    cache_write INTEGER NOT NULL DEFAULT 0,
    cost REAL NOT NULL DEFAULT 0,
    error TEXT,
    started_at TEXT,
    finished_at TEXT
);
CREATE INDEX stages_run ON stages(run_id, id);
CREATE TABLE events (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    stage_id INTEGER NOT NULL REFERENCES stages(id) ON DELETE CASCADE,
    ts TEXT NOT NULL,
    json TEXT NOT NULL
);
CREATE INDEX events_stage ON events(stage_id, id);
CREATE TABLE plan_versions (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    version INTEGER NOT NULL,
    content TEXT NOT NULL,
    author TEXT NOT NULL,
    feedback TEXT,
    created_at TEXT NOT NULL
);
CREATE INDEX plan_versions_run ON plan_versions(run_id, version);
CREATE TABLE findings (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    stage_id INTEGER NOT NULL REFERENCES stages(id) ON DELETE CASCADE,
    pass INTEGER NOT NULL,
    severity TEXT NOT NULL,
    file TEXT,
    line INTEGER,
    title TEXT NOT NULL,
    description TEXT NOT NULL,
    status TEXT NOT NULL,
    reason TEXT
);
CREATE INDEX findings_run ON findings(run_id, id);
CREATE TABLE validations (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    stage_id INTEGER NOT NULL REFERENCES stages(id) ON DELETE CASCADE,
    command TEXT NOT NULL,
    source TEXT NOT NULL,
    exit_code INTEGER NOT NULL,
    ok INTEGER NOT NULL,
    output TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX validations_run ON validations(run_id, id);
CREATE TABLE feedback (
    id INTEGER PRIMARY KEY,
    run_id TEXT NOT NULL REFERENCES runs(id) ON DELETE CASCADE,
    round INTEGER NOT NULL,
    target TEXT NOT NULL,
    summary TEXT NOT NULL,
    comments_json TEXT NOT NULL,
    created_at TEXT NOT NULL
);
CREATE INDEX feedback_run ON feedback(run_id, round);
"#];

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
    serde_json::from_value(serde_json::Value::String(s.to_owned()))
        .map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn json_col<T: DeserializeOwned>(s: &str) -> rusqlite::Result<T> {
    serde_json::from_str(s).map_err(|e| rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e)))
}

fn to_json<T: Serialize>(v: &T) -> Result<String> {
    serde_json::to_string(v).context("serializing to JSON")
}

#[derive(Clone)]
pub struct Db {
    conn: Arc<Mutex<Connection>>,
    /// Last allocated stage event `seq` (persisted events use it as their row id).
    event_seq: Arc<AtomicI64>,
}

impl Db {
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
            tx.execute_batch(sql).with_context(|| format!("applying migration {}", i + 1))?;
            tx.execute_batch(&format!("PRAGMA user_version = {}", i + 1))?;
            tx.commit()?;
        }
        conn.execute(
            "INSERT OR IGNORE INTO settings (id, json) VALUES (1, ?1)",
            params![to_json(&default_settings())?],
        )?;
        let event_seq: i64 = conn.query_row("SELECT COALESCE(MAX(id), 0) FROM events", [], |r| r.get(0))?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)), event_seq: Arc::new(AtomicI64::new(event_seq)) })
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
            let mut guard = conn.lock().map_err(|_| anyhow!("database mutex poisoned"))?;
            f(&mut guard)
        })
        .await
        .context("database task panicked")?
    }

    // ---- settings / models cache ---------------------------------------------------------------

    pub async fn get_settings(&self) -> Result<GlobalSettings> {
        self.call(|c| {
            let json: String = c.query_row("SELECT json FROM settings WHERE id = 1", [], |r| r.get(0))?;
            serde_json::from_str(&json).context("parsing stored settings")
        })
        .await
    }

    pub async fn save_settings(&self, settings: &GlobalSettings) -> Result<()> {
        let json = to_json(settings)?;
        self.call(move |c| {
            c.execute("INSERT INTO settings (id, json) VALUES (1, ?1) ON CONFLICT(id) DO UPDATE SET json = excluded.json", params![json])?;
            Ok(())
        })
        .await
    }

    pub async fn get_models_cache(&self) -> Result<Option<Vec<ModelInfo>>> {
        self.call(|c| {
            let json: Option<String> =
                c.query_row("SELECT json FROM models_cache WHERE id = 1", [], |r| r.get(0)).optional()?;
            json.map(|j| serde_json::from_str(&j).context("parsing models cache")).transpose()
        })
        .await
    }

    pub async fn save_models_cache(&self, models: &[ModelInfo]) -> Result<()> {
        let json = to_json(&models)?;
        self.call(move |c| {
            c.execute(
                "INSERT INTO models_cache (id, json, fetched_at) VALUES (1, ?1, ?2)
                 ON CONFLICT(id) DO UPDATE SET json = excluded.json, fetched_at = excluded.fetched_at",
                params![json, now()],
            )?;
            Ok(())
        })
        .await
    }

    // ---- prompts -------------------------------------------------------------------------------

    /// Newest first.
    pub async fn list_prompt_versions(&self, role: Role, scope: PromptScope, repo_id: Option<Id>) -> Result<Vec<PromptVersion>> {
        self.call(move |c| {
            let mut st = c.prepare(
                "SELECT id, role, scope, repo_id, version, content, created_at FROM prompts
                 WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3 ORDER BY version DESC",
            )?;
            let rows = st.query_map(params![enc(&role), enc(&scope), repo_id], prompt_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn save_prompt(&self, role: Role, scope: PromptScope, repo_id: Option<Id>, content: String) -> Result<PromptVersion> {
        self.call(move |c| {
            let tx = c.transaction()?;
            let version: i64 = tx.query_row(
                "SELECT COALESCE(MAX(version), 0) + 1 FROM prompts WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3",
                params![enc(&role), enc(&scope), repo_id],
                |r| r.get(0),
            )?;
            tx.execute(
                "INSERT INTO prompts (role, scope, repo_id, version, content, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![enc(&role), enc(&scope), repo_id, version, content, now()],
            )?;
            let id = tx.last_insert_rowid();
            let pv = tx.query_row(
                "SELECT id, role, scope, repo_id, version, content, created_at FROM prompts WHERE id = ?1",
                [id],
                prompt_row,
            )?;
            tx.commit()?;
            Ok(pv)
        })
        .await
    }

    /// Content of the active (latest) version, if any.
    pub async fn latest_prompt(&self, role: Role, scope: PromptScope, repo_id: Option<Id>) -> Result<Option<String>> {
        self.call(move |c| {
            Ok(c.query_row(
                "SELECT content FROM prompts WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3 ORDER BY version DESC LIMIT 1",
                params![enc(&role), enc(&scope), repo_id],
                |r| r.get(0),
            )
            .optional()?)
        })
        .await
    }

    /// Deletes every version of (role, scope, repo). Returns the number of deleted versions.
    pub async fn delete_prompts(&self, role: Role, scope: PromptScope, repo_id: Option<Id>) -> Result<usize> {
        self.call(move |c| {
            Ok(c.execute(
                "DELETE FROM prompts WHERE role = ?1 AND scope = ?2 AND repo_id IS ?3",
                params![enc(&role), enc(&scope), repo_id],
            )?)
        })
        .await
    }

    // ---- host accounts -------------------------------------------------------------------------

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

    // ---- repos ---------------------------------------------------------------------------------

    pub async fn list_repos(&self) -> Result<Vec<Repo>> {
        self.call(|c| {
            let mut st = c.prepare(&format!("{REPO_SELECT} ORDER BY name COLLATE NOCASE, id"))?;
            let rows = st.query_map([], repo_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn get_repo(&self, id: Id) -> Result<Repo> {
        self.call(move |c| {
            c.query_row(&format!("{REPO_SELECT} WHERE id = ?1"), [id], repo_row)
                .optional()?
                .ok_or_else(|| anyhow!("repo {id} not found"))
        })
        .await
    }

    /// `repo.id` and `repo.created_at` are assigned.
    pub async fn insert_repo(&self, repo: Repo) -> Result<Repo> {
        let settings = to_json(&repo.settings)?;
        self.call(move |c| {
            let created_at = now();
            c.execute(
                "INSERT INTO repos (name, kind, local_path, remote_url, host_account_id, default_branch, settings_json, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![
                    repo.name,
                    enc(&repo.kind),
                    repo.local_path,
                    repo.remote_url,
                    repo.host_account_id,
                    repo.default_branch,
                    settings,
                    created_at
                ],
            )?;
            Ok(Repo { id: c.last_insert_rowid(), created_at, ..repo })
        })
        .await
    }

    pub async fn update_repo_settings(&self, id: Id, settings: &RepoSettings) -> Result<Repo> {
        let json = to_json(settings)?;
        self.call(move |c| {
            if c.execute("UPDATE repos SET settings_json = ?2 WHERE id = ?1", params![id, json])? == 0 {
                anyhow::bail!("repo {id} not found");
            }
            Ok(c.query_row(&format!("{REPO_SELECT} WHERE id = ?1"), [id], repo_row)?)
        })
        .await
    }

    pub async fn update_repo_host_account(&self, id: Id, host_account_id: Option<Id>) -> Result<Repo> {
        self.call(move |c| {
            if c.execute("UPDATE repos SET host_account_id = ?2 WHERE id = ?1", params![id, host_account_id])? == 0 {
                anyhow::bail!("repo {id} not found");
            }
            Ok(c.query_row(&format!("{REPO_SELECT} WHERE id = ?1"), [id], repo_row)?)
        })
        .await
    }

    /// Deletes the repo and (cascading) its runs and prompts.
    pub async fn delete_repo(&self, id: Id) -> Result<()> {
        self.call(move |c| {
            c.execute("DELETE FROM repos WHERE id = ?1", [id])?;
            Ok(())
        })
        .await
    }

    // ---- runs ----------------------------------------------------------------------------------

    /// Insert a new run (status, timestamps and usage as given/derived).
    pub async fn insert_run(&self, run: &Run) -> Result<Run> {
        let run = run.clone();
        let overrides = to_json(&run.overrides)?;
        self.call(move |c| {
            c.execute(
                "INSERT INTO runs (id, repo_id, title, prompt, status, base_branch, base_sha, branch, workspace_path,
                    overrides_json, review_pass, pr_title, pr_body, pr_draft, pr_url, error, created_at, updated_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?17)",
                params![
                    run.id,
                    run.repo_id,
                    run.title,
                    run.prompt,
                    enc(&run.status),
                    run.base_branch,
                    run.base_sha,
                    run.branch,
                    run.workspace_path,
                    overrides,
                    run.review_pass,
                    run.pr_title,
                    run.pr_body,
                    run.pr_draft,
                    run.pr_url,
                    run.error,
                    now()
                ],
            )?;
            get_run(c, &run.id)
        })
        .await
    }

    pub async fn get_run(&self, id: &str) -> Result<Run> {
        let id = id.to_owned();
        self.call(move |c| get_run(c, &id)).await
    }

    /// Newest first.
    pub async fn list_runs(&self) -> Result<Vec<Run>> {
        self.call(|c| {
            let mut st = c.prepare(&format!("{RUN_SELECT} ORDER BY r.created_at DESC, r.id"))?;
            let rows = st.query_map([], run_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn runs_for_repo(&self, repo_id: Id) -> Result<Vec<Run>> {
        self.call(move |c| {
            let mut st = c.prepare(&format!("{RUN_SELECT} WHERE r.repo_id = ?1 ORDER BY r.created_at DESC"))?;
            let rows = st.query_map([repo_id], run_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    /// Agent image tag recorded at Prepare.
    pub async fn run_image(&self, id: &str) -> Result<Option<String>> {
        let id = id.to_owned();
        self.call(move |c| Ok(c.query_row("SELECT image FROM runs WHERE id = ?1", [id], |r| r.get(0))?)).await
    }

    /// Apply `patch` (always bumps `updated_at`) and return the updated run.
    pub async fn update_run(&self, id: &str, patch: RunPatch) -> Result<Run> {
        let id = id.to_owned();
        self.call(move |c| {
            let mut sets: Vec<&str> = vec!["updated_at = ?"];
            let mut vals: Vec<SqlValue> = vec![now().into()];
            let mut put = |col: &'static str, v: SqlValue| {
                sets.push(col);
                vals.push(v);
            };
            if let Some(s) = patch.status {
                put("status = ?", enc(&s).into());
            }
            if let Some(e) = patch.error {
                put("error = ?", e.map_or(SqlValue::Null, SqlValue::from));
            }
            if let Some(v) = patch.base_sha {
                put("base_sha = ?", v.into());
            }
            if let Some(v) = patch.workspace_path {
                put("workspace_path = ?", v.map_or(SqlValue::Null, SqlValue::from));
            }
            if let Some(v) = patch.image {
                put("image = ?", v.into());
            }
            if let Some(v) = patch.review_pass {
                put("review_pass = ?", i64::from(v).into());
            }
            if let Some(v) = patch.pr_title {
                put("pr_title = ?", v.into());
            }
            if let Some(v) = patch.pr_body {
                put("pr_body = ?", v.into());
            }
            if let Some(v) = patch.pr_draft {
                put("pr_draft = ?", i64::from(v).into());
            }
            if let Some(v) = patch.pr_url {
                put("pr_url = ?", v.into());
            }
            vals.push(id.clone().into());
            let sql = format!("UPDATE runs SET {} WHERE id = ?", sets.join(", "));
            if c.execute(&sql, params_from_iter(vals))? == 0 {
                anyhow::bail!("run {id} not found");
            }
            get_run(c, &id)
        })
        .await
    }

    /// Startup recovery; returns the ids of runs that were marked `Failed`.
    pub async fn recover_interrupted(&self) -> Result<Vec<RunId>> {
        self.call(|c| {
            let tx = c.transaction()?;
            let ts = now();
            tx.execute(
                "UPDATE stages SET status = 'failed', error = 'interrupted: the app quit while this stage was running',
                    finished_at = ?1 WHERE status IN ('running', 'queued')",
                [&ts],
            )?;
            let ids: Vec<RunId> = {
                let mut st = tx.prepare(
                    "SELECT id FROM runs WHERE status IN ('planning', 'implementing', 'reviewing', 'writing_pr', 'pushing')",
                )?;
                st.query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?
            };
            for id in &ids {
                tx.execute(
                    "UPDATE runs SET status = 'failed', error = 'interrupted: the app quit while the run was working',
                        updated_at = ?2 WHERE id = ?1",
                    params![id, ts],
                )?;
            }
            tx.commit()?;
            Ok(ids)
        })
        .await
    }

    // ---- stages --------------------------------------------------------------------------------

    /// New `queued` stage.
    pub async fn insert_stage(
        &self,
        run_id: &str,
        kind: StageKind,
        iteration: u32,
        model: Option<RoleModel>,
        params: &StageParams,
    ) -> Result<Stage> {
        let run_id = run_id.to_owned();
        let params = to_json(params)?;
        self.call(move |c| {
            c.execute(
                "INSERT INTO stages (run_id, kind, iteration, status, model, thinking, params_json)
                 VALUES (?1, ?2, ?3, 'queued', ?4, ?5, ?6)",
                params![
                    run_id,
                    enc(&kind),
                    iteration,
                    model.as_ref().map(|m| m.model.clone()),
                    model.as_ref().map(|m| m.thinking.clone()),
                    params
                ],
            )?;
            get_stage(c, c.last_insert_rowid())
        })
        .await
    }

    pub async fn get_stage(&self, id: Id) -> Result<Stage> {
        self.call(move |c| get_stage(c, id)).await
    }

    pub async fn stage_params(&self, id: Id) -> Result<StageParams> {
        self.call(move |c| {
            let json: String = c.query_row("SELECT params_json FROM stages WHERE id = ?1", [id], |r| r.get(0))?;
            serde_json::from_str(&json).context("parsing stage params")
        })
        .await
    }

    /// Oldest first.
    pub async fn list_stages(&self, run_id: &str) -> Result<Vec<Stage>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{STAGE_SELECT} WHERE run_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([run_id], stage_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    /// `queued` → `running`.
    pub async fn start_stage(&self, id: Id, start_sha: Option<String>) -> Result<Stage> {
        self.call(move |c| {
            c.execute(
                "UPDATE stages SET status = 'running', start_sha = ?2, started_at = ?3 WHERE id = ?1",
                params![id, start_sha, now()],
            )?;
            get_stage(c, id)
        })
        .await
    }

    pub async fn set_stage_usage(&self, id: Id, usage: &Usage) -> Result<()> {
        let u = usage.clone();
        self.call(move |c| {
            c.execute(
                "UPDATE stages SET input = ?2, output = ?3, cache_read = ?4, cache_write = ?5, cost = ?6 WHERE id = ?1",
                params![id, u.input as i64, u.output as i64, u.cache_read as i64, u.cache_write as i64, u.cost],
            )?;
            Ok(())
        })
        .await
    }

    pub async fn finish_stage(&self, id: Id, status: StageStatus, end_sha: Option<String>, error: Option<String>) -> Result<Stage> {
        self.call(move |c| {
            c.execute(
                "UPDATE stages SET status = ?2, end_sha = ?3, error = ?4, finished_at = ?5,
                    started_at = COALESCE(started_at, ?5) WHERE id = ?1",
                params![id, enc(&status), end_sha, error, now()],
            )?;
            get_stage(c, id)
        })
        .await
    }

    // ---- events --------------------------------------------------------------------------------

    /// Stores the event with `event.seq` (from `next_event_seq`) as its row id.
    pub async fn insert_event(&self, event: &StageEvent) -> Result<()> {
        let json = to_json(&event.body)?;
        let (seq, run_id, stage_id, ts) = (event.seq, event.run_id.clone(), event.stage_id, event.ts.clone());
        self.call(move |c| {
            c.execute(
                "INSERT INTO events (id, run_id, stage_id, ts, json) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![seq, run_id, stage_id, ts, json],
            )?;
            Ok(())
        })
        .await
    }

    /// Oldest first.
    pub async fn list_events(&self, stage_id: Id) -> Result<Vec<StageEvent>> {
        self.call(move |c| {
            let mut st = c.prepare("SELECT id, run_id, stage_id, ts, json FROM events WHERE stage_id = ?1 ORDER BY id")?;
            let rows = st.query_map([stage_id], |r| {
                Ok(StageEvent {
                    seq: r.get(0)?,
                    run_id: r.get(1)?,
                    stage_id: r.get(2)?,
                    ts: r.get(3)?,
                    body: json_col(&r.get::<_, String>(4)?)?,
                })
            })?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    // ---- plan versions -------------------------------------------------------------------------

    pub async fn insert_plan_version(
        &self,
        run_id: &str,
        content: String,
        author: PlanAuthor,
        feedback: Option<String>,
    ) -> Result<PlanVersion> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            let version: i64 =
                tx.query_row("SELECT COALESCE(MAX(version), 0) + 1 FROM plan_versions WHERE run_id = ?1", [&run_id], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO plan_versions (run_id, version, content, author, feedback, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![run_id, version, content, enc(&author), feedback, now()],
            )?;
            let id = tx.last_insert_rowid();
            let pv = tx.query_row(&format!("{PLAN_SELECT} WHERE id = ?1"), [id], plan_row)?;
            tx.commit()?;
            Ok(pv)
        })
        .await
    }

    /// Oldest first.
    pub async fn list_plan_versions(&self, run_id: &str) -> Result<Vec<PlanVersion>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{PLAN_SELECT} WHERE run_id = ?1 ORDER BY version"))?;
            let rows = st.query_map([run_id], plan_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn latest_plan(&self, run_id: &str) -> Result<Option<PlanVersion>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            Ok(c.query_row(&format!("{PLAN_SELECT} WHERE run_id = ?1 ORDER BY version DESC LIMIT 1"), [run_id], plan_row)
                .optional()?)
        })
        .await
    }

    // ---- findings ------------------------------------------------------------------------------

    pub async fn insert_findings(&self, run_id: &str, stage_id: Id, pass: u32, findings: Vec<NewFinding>) -> Result<()> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let tx = c.transaction()?;
            {
                let mut st = tx.prepare(
                    "INSERT INTO findings (run_id, stage_id, pass, severity, file, line, title, description, status, reason)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                )?;
                for f in findings {
                    st.execute(params![
                        run_id,
                        stage_id,
                        pass,
                        enc(&f.severity),
                        f.file,
                        f.line,
                        f.title,
                        f.description,
                        enc(&f.status),
                        f.reason
                    ])?;
                }
            }
            tx.commit()?;
            Ok(())
        })
        .await
    }

    pub async fn list_findings(&self, run_id: &str) -> Result<Vec<Finding>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{FINDING_SELECT} WHERE run_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([run_id], finding_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn stage_findings(&self, stage_id: Id) -> Result<Vec<Finding>> {
        self.call(move |c| {
            let mut st = c.prepare(&format!("{FINDING_SELECT} WHERE stage_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([stage_id], finding_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    // ---- validations ---------------------------------------------------------------------------

    pub async fn insert_validation(&self, run_id: &str, stage_id: Id, v: NewValidation) -> Result<ValidationResult> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            c.execute(
                "INSERT INTO validations (run_id, stage_id, command, source, exit_code, ok, output, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                params![run_id, stage_id, v.command, v.source, v.exit_code, v.exit_code == 0, v.output, now()],
            )?;
            let id = c.last_insert_rowid();
            Ok(c.query_row(&format!("{VALIDATION_SELECT} WHERE id = ?1"), [id], validation_row)?)
        })
        .await
    }

    pub async fn list_validations(&self, run_id: &str) -> Result<Vec<ValidationResult>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{VALIDATION_SELECT} WHERE run_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([run_id], validation_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    pub async fn stage_validations(&self, stage_id: Id) -> Result<Vec<ValidationResult>> {
        self.call(move |c| {
            let mut st = c.prepare(&format!("{VALIDATION_SELECT} WHERE stage_id = ?1 ORDER BY id"))?;
            let rows = st.query_map([stage_id], validation_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    // ---- change feedback -----------------------------------------------------------------------

    pub async fn insert_feedback(&self, run_id: &str, input: &ChangeFeedbackInput) -> Result<ChangeFeedback> {
        let run_id = run_id.to_owned();
        let input = input.clone();
        let comments = to_json(&input.comments)?;
        self.call(move |c| {
            let tx = c.transaction()?;
            let round: i64 =
                tx.query_row("SELECT COALESCE(MAX(round), 0) + 1 FROM feedback WHERE run_id = ?1", [&run_id], |r| r.get(0))?;
            tx.execute(
                "INSERT INTO feedback (run_id, round, target, summary, comments_json, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![run_id, round, enc(&input.target), input.summary, comments, now()],
            )?;
            let id = tx.last_insert_rowid();
            let fb = tx.query_row(&format!("{FEEDBACK_SELECT} WHERE id = ?1"), [id], feedback_row)?;
            tx.commit()?;
            Ok(fb)
        })
        .await
    }

    pub async fn get_feedback(&self, id: Id) -> Result<ChangeFeedback> {
        self.call(move |c| {
            c.query_row(&format!("{FEEDBACK_SELECT} WHERE id = ?1"), [id], feedback_row)
                .optional()?
                .ok_or_else(|| anyhow!("feedback {id} not found"))
        })
        .await
    }

    /// Oldest first.
    pub async fn list_feedback(&self, run_id: &str) -> Result<Vec<ChangeFeedback>> {
        let run_id = run_id.to_owned();
        self.call(move |c| {
            let mut st = c.prepare(&format!("{FEEDBACK_SELECT} WHERE run_id = ?1 ORDER BY round"))?;
            let rows = st.query_map([run_id], feedback_row)?;
            Ok(rows.collect::<rusqlite::Result<_>>()?)
        })
        .await
    }

    /// Full run detail for the UI.
    pub async fn run_detail(&self, run_id: &str) -> Result<RunDetail> {
        Ok(RunDetail {
            run: self.get_run(run_id).await?,
            stages: self.list_stages(run_id).await?,
            plan_versions: self.list_plan_versions(run_id).await?,
            findings: self.list_findings(run_id).await?,
            validations: self.list_validations(run_id).await?,
            feedback: self.list_feedback(run_id).await?,
        })
    }
}

// ---- row mapping ---------------------------------------------------------------------------------

fn prompt_row(r: &Row) -> rusqlite::Result<PromptVersion> {
    Ok(PromptVersion {
        id: r.get(0)?,
        role: dec(&r.get::<_, String>(1)?)?,
        scope: dec(&r.get::<_, String>(2)?)?,
        repo_id: r.get(3)?,
        version: r.get(4)?,
        content: r.get(5)?,
        created_at: r.get(6)?,
    })
}

fn account_row(r: &Row) -> rusqlite::Result<HostAccount> {
    Ok(HostAccount {
        id: r.get(0)?,
        kind: dec(&r.get::<_, String>(1)?)?,
        label: r.get(2)?,
        base_url: r.get(3)?,
        api_url: r.get(4)?,
        username: r.get(5)?,
    })
}

const REPO_SELECT: &str =
    "SELECT id, name, kind, local_path, remote_url, host_account_id, default_branch, settings_json, created_at FROM repos";

fn repo_row(r: &Row) -> rusqlite::Result<Repo> {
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

const RUN_SELECT: &str = "SELECT r.id, r.repo_id, p.name, r.title, r.prompt, r.status, r.base_branch, r.base_sha, r.branch,
        r.workspace_path, r.overrides_json, r.review_pass, r.pr_title, r.pr_body, r.pr_draft, r.pr_url, r.error,
        r.created_at, r.updated_at,
        COALESCE(u.input, 0), COALESCE(u.output, 0), COALESCE(u.cache_read, 0), COALESCE(u.cache_write, 0), COALESCE(u.cost, 0)
    FROM runs r JOIN repos p ON p.id = r.repo_id
    LEFT JOIN (SELECT run_id, SUM(input) AS input, SUM(output) AS output, SUM(cache_read) AS cache_read,
                      SUM(cache_write) AS cache_write, SUM(cost) AS cost
               FROM stages GROUP BY run_id) u ON u.run_id = r.id";

fn run_row(r: &Row) -> rusqlite::Result<Run> {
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

fn get_run(c: &Connection, id: &str) -> Result<Run> {
    c.query_row(&format!("{RUN_SELECT} WHERE r.id = ?1"), [id], run_row)
        .optional()?
        .ok_or_else(|| anyhow!("run {id} not found"))
}

const STAGE_SELECT: &str = "SELECT id, run_id, kind, iteration, status, model, thinking, start_sha, end_sha,
        input, output, cache_read, cache_write, cost, error, started_at, finished_at FROM stages";

fn stage_row(r: &Row) -> rusqlite::Result<Stage> {
    Ok(Stage {
        id: r.get(0)?,
        run_id: r.get(1)?,
        kind: dec(&r.get::<_, String>(2)?)?,
        iteration: r.get(3)?,
        status: dec(&r.get::<_, String>(4)?)?,
        model: r.get(5)?,
        thinking: r.get(6)?,
        start_sha: r.get(7)?,
        end_sha: r.get(8)?,
        usage: Usage {
            input: r.get::<_, i64>(9)?.max(0) as u64,
            output: r.get::<_, i64>(10)?.max(0) as u64,
            cache_read: r.get::<_, i64>(11)?.max(0) as u64,
            cache_write: r.get::<_, i64>(12)?.max(0) as u64,
            cost: r.get(13)?,
        },
        error: r.get(14)?,
        started_at: r.get(15)?,
        finished_at: r.get(16)?,
    })
}

fn get_stage(c: &Connection, id: Id) -> Result<Stage> {
    c.query_row(&format!("{STAGE_SELECT} WHERE id = ?1"), [id], stage_row)
        .optional()?
        .ok_or_else(|| anyhow!("stage {id} not found"))
}

const PLAN_SELECT: &str = "SELECT id, run_id, version, content, author, feedback, created_at FROM plan_versions";

fn plan_row(r: &Row) -> rusqlite::Result<PlanVersion> {
    Ok(PlanVersion {
        id: r.get(0)?,
        run_id: r.get(1)?,
        version: r.get(2)?,
        content: r.get(3)?,
        author: dec(&r.get::<_, String>(4)?)?,
        feedback: r.get(5)?,
        created_at: r.get(6)?,
    })
}

const FINDING_SELECT: &str =
    "SELECT id, run_id, stage_id, pass, severity, file, line, title, description, status, reason FROM findings";

fn finding_row(r: &Row) -> rusqlite::Result<Finding> {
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

const VALIDATION_SELECT: &str =
    "SELECT id, run_id, stage_id, command, source, exit_code, ok, output, created_at FROM validations";

fn validation_row(r: &Row) -> rusqlite::Result<ValidationResult> {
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

const FEEDBACK_SELECT: &str = "SELECT id, run_id, round, target, summary, comments_json, created_at FROM feedback";

fn feedback_row(r: &Row) -> rusqlite::Result<ChangeFeedback> {
    Ok(ChangeFeedback {
        id: r.get(0)?,
        run_id: r.get(1)?,
        round: r.get(2)?,
        target: dec(&r.get::<_, String>(3)?)?,
        summary: r.get(4)?,
        comments: json_col(&r.get::<_, String>(5)?)?,
        created_at: r.get(6)?,
    })
}
