PRAGMA foreign_keys = ON;

BEGIN;

CREATE TABLE IF NOT EXISTS tasks (
    task_id TEXT PRIMARY KEY,
    display_name TEXT NOT NULL,
    status TEXT NOT NULL,
    task_dir TEXT NOT NULL,
    created_at TEXT NOT NULL,
    updated_at TEXT NOT NULL,
    runtime_config_json TEXT NOT NULL,
    summary_snapshot_json TEXT NOT NULL,
    recovery_cursor TEXT,
    mirror_state TEXT NOT NULL DEFAULT 'pending'
);

CREATE TABLE IF NOT EXISTS task_items (
    item_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    seq_no INTEGER NOT NULL,
    raw_input TEXT NOT NULL,
    normalized_doi TEXT NOT NULL,
    source_row_index INTEGER NOT NULL,
    state TEXT NOT NULL,
    retryable INTEGER NOT NULL,
    retry_count INTEGER NOT NULL DEFAULT 0,
    next_retry_at TEXT,
    failure_stage TEXT,
    failure_code TEXT,
    failure_message TEXT,
    duplicate_of TEXT,
    canonical_item_id TEXT,
    metadata_path TEXT,
    pdf_path TEXT,
    source_path TEXT,
    FOREIGN KEY (task_id) REFERENCES tasks(task_id) ON DELETE CASCADE,
    UNIQUE (task_id, seq_no)
);

CREATE TABLE IF NOT EXISTS task_events (
    event_id INTEGER PRIMARY KEY AUTOINCREMENT,
    task_id TEXT NOT NULL,
    item_id TEXT,
    event_name TEXT NOT NULL,
    payload_json TEXT NOT NULL,
    occurred_at TEXT NOT NULL,
    created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP,
    FOREIGN KEY (task_id) REFERENCES tasks(task_id) ON DELETE CASCADE,
    FOREIGN KEY (item_id) REFERENCES task_items(item_id) ON DELETE SET NULL
);

CREATE TABLE IF NOT EXISTS provider_attempts (
    attempt_id TEXT PRIMARY KEY,
    task_id TEXT NOT NULL,
    item_id TEXT NOT NULL,
    provider_name TEXT NOT NULL,
    provider_kind TEXT NOT NULL,
    stage TEXT NOT NULL,
    request_key TEXT NOT NULL,
    http_status INTEGER,
    result_status TEXT NOT NULL,
    error_code TEXT,
    latency_ms INTEGER NOT NULL,
    attempt_no INTEGER NOT NULL,
    budget_cost INTEGER NOT NULL,
    started_at TEXT NOT NULL,
    finished_at TEXT NOT NULL,
    FOREIGN KEY (task_id) REFERENCES tasks(task_id) ON DELETE CASCADE,
    FOREIGN KEY (item_id) REFERENCES task_items(item_id) ON DELETE CASCADE
);

CREATE TABLE IF NOT EXISTS app_settings (
    settings_key TEXT PRIMARY KEY CHECK (settings_key = 'active'),
    settings_json TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE IF NOT EXISTS artifact_cache_entries (
    cache_key TEXT PRIMARY KEY,
    artifact_kind TEXT NOT NULL,
    doi TEXT,
    sha256 TEXT,
    stored_path TEXT NOT NULL,
    metadata_json TEXT,
    created_at TEXT NOT NULL,
    last_hit_at TEXT,
    hit_count INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_task_items_task_state
    ON task_items(task_id, state);

CREATE INDEX IF NOT EXISTS idx_task_events_task_time
    ON task_events(task_id, occurred_at, event_id);

CREATE INDEX IF NOT EXISTS idx_provider_attempts_task_item
    ON provider_attempts(task_id, item_id, started_at);

CREATE INDEX IF NOT EXISTS idx_artifact_cache_entries_doi
    ON artifact_cache_entries(doi);

CREATE INDEX IF NOT EXISTS idx_artifact_cache_entries_sha256
    ON artifact_cache_entries(sha256);

PRAGMA user_version = 1;

COMMIT;
