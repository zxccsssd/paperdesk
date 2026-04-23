use super::TableSpec;
use super::MINIMAL_TABLES;

pub const INITIAL_MIGRATION_ID: &str = "0001_initial";
pub const LATEST_SCHEMA_VERSION: u32 = 1;
pub const MIGRATION_STRATEGY: &str =
    "append-only sql files; released migration numbers are immutable and new schema changes must append";
pub const INITIAL_MIGRATION_SQL: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../migrations/0001_initial.sql"
));

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MigrationDescriptor {
    pub version: u32,
    pub id: &'static str,
    pub file_name: &'static str,
    pub summary: &'static str,
}

pub const MIGRATION_PLAN: &[MigrationDescriptor] = &[MigrationDescriptor {
    version: LATEST_SCHEMA_VERSION,
    id: INITIAL_MIGRATION_ID,
    file_name: "0001_initial.sql",
    summary: "Bootstrap the minimal SQLite tables required by the M1 core baseline.",
}];

pub fn migrations() -> &'static [MigrationDescriptor] {
    MIGRATION_PLAN
}

pub fn latest_schema_version() -> u32 {
    LATEST_SCHEMA_VERSION
}

pub fn initial_migration_sql() -> &'static str {
    INITIAL_MIGRATION_SQL
}

pub fn required_tables() -> &'static [TableSpec] {
    MINIMAL_TABLES
}
