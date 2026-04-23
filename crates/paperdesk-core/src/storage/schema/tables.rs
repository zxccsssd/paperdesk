#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TableSpec {
    pub name: &'static str,
    pub purpose: &'static str,
}

pub const TASKS_TABLE: TableSpec = TableSpec {
    name: "tasks",
    purpose: "runtime fact source for task-level snapshots and recovery cursors",
};

pub const TASK_ITEMS_TABLE: TableSpec = TableSpec {
    name: "task_items",
    purpose: "per-item execution state, retry metadata, and mirrored artifact paths",
};

pub const TASK_EVENTS_TABLE: TableSpec = TableSpec {
    name: "task_events",
    purpose: "append-only event payload archive for UI/event-bus replay",
};

pub const PROVIDER_ATTEMPTS_TABLE: TableSpec = TableSpec {
    name: "provider_attempts",
    purpose: "provider audit trail, latency capture, and budget accounting",
};

pub const APP_SETTINGS_TABLE: TableSpec = TableSpec {
    name: "app_settings",
    purpose: "sanitized application settings snapshot with external secret storage hooks",
};

pub const ARTIFACT_CACHE_ENTRIES_TABLE: TableSpec = TableSpec {
    name: "artifact_cache_entries",
    purpose: "future cross-task cache index for metadata and PDF reuse",
};

pub const MINIMAL_TABLES: &[TableSpec] = &[
    TASKS_TABLE,
    TASK_ITEMS_TABLE,
    TASK_EVENTS_TABLE,
    PROVIDER_ATTEMPTS_TABLE,
    APP_SETTINGS_TABLE,
    ARTIFACT_CACHE_ENTRIES_TABLE,
];
