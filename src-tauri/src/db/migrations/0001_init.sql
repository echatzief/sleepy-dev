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
