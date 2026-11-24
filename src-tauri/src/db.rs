//! SQLite persistence (`<data>/db.sqlite`, WAL). Access is serialized through one connection on a
//! blocking thread.
//!
//! Tables:
//! - `settings(id=1, json)`                        GlobalSettings
//! - `prompts(id, role, scope, repo_id, version, content, created_at)`
//! - `models_cache(id=1, json, fetched_at)`
//! - `host_accounts(id, kind, label, base_url, api_url, username)`
//! - `repos(id, name, kind, local_path, remote_url, host_account_id, default_branch, settings_json, created_at)`
//! - `runs(id, repo_id, title, prompt, status, base_branch, base_sha, branch, workspace_path,
//!         overrides_json, review_pass, pr_title, pr_body, pr_draft, pr_url, error, created_at, updated_at)`
//! - `stages(id, run_id, kind, iteration, status, model, thinking, start_sha, end_sha,
//!           input, output, cache_read, cache_write, cost, error, started_at, finished_at)`
//! - `events(id, run_id, stage_id, ts, json)`       persisted StageEventBody (no deltas)
//! - `plan_versions(id, run_id, version, content, author, feedback, created_at)`
//! - `findings(id, run_id, stage_id, pass, severity, file, line, title, description, status, reason)`
//! - `validations(id, run_id, stage_id, command, source, exit_code, ok, output, created_at)`
//! - `feedback(id, run_id, round, target, summary, comments_json, created_at)`
//!
//! On startup, stages left `running`/`queued` are marked `failed` ("interrupted") and their runs
//! `Failed`, so the UI offers "retry stage".

pub struct Db {
    // Implementation-defined.
}
