use super::{
    MigrationRepository, PersistedTaskBundle, SettingsRepository, TaskBundleRepository,
    TaskEventEnvelope, TaskEventRepository, TaskRepository, MIRROR_STATE_READY,
};
use crate::storage::schema::migrations;
use crate::{
    AppSettings, ContractError, FailureCode, FailureStage, GetTaskItemsResponse,
    GetTaskProviderAttemptsResponse, ItemState, ProviderAttemptAudit, TaskDetailResponse,
    TaskFilter, TaskItemRecord, TaskListItem, TaskProviderAttemptView, TaskRecord,
};
use rusqlite::{params, Connection, OptionalExtension, Row, Transaction};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct SqliteRepository {
    db_path: PathBuf,
}

impl SqliteRepository {
    pub fn new(db_path: impl Into<PathBuf>) -> Self {
        Self {
            db_path: db_path.into(),
        }
    }

    pub fn db_path(&self) -> &Path {
        &self.db_path
    }

    pub fn mirror_state(&self, task_id: &str) -> Result<Option<String>, ContractError> {
        let conn = self.open_connection()?;
        conn.query_row(
            "SELECT mirror_state FROM tasks WHERE task_id = ?1",
            params![task_id],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(sql_error)
    }

    pub fn list_task_events(&self, task_id: &str) -> Result<Vec<TaskEventEnvelope>, ContractError> {
        let conn = self.open_connection()?;
        let mut stmt = conn
            .prepare(
                "SELECT task_id, item_id, event_name, payload_json, occurred_at
                 FROM task_events
                 WHERE task_id = ?1
                 ORDER BY event_id ASC",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(params![task_id], map_event_row)
            .map_err(sql_error)?;
        collect_rows(rows)
    }

    pub fn list_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<Vec<ProviderAttemptAudit>, ContractError> {
        let conn = self.open_connection()?;
        let mut stmt = conn
            .prepare(
                "SELECT attempt_id, task_id, item_id, provider_name, provider_kind, stage,
                        request_key, http_status, result_status, error_code, latency_ms,
                        attempt_no, budget_cost, started_at, finished_at
                 FROM provider_attempts
                 WHERE task_id = ?1
                 ORDER BY started_at ASC, attempt_id ASC",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(params![task_id], map_audit_row)
            .map_err(sql_error)?;
        collect_rows(rows)
    }

    fn open_connection(&self) -> Result<Connection, ContractError> {
        if let Some(parent) = self.db_path.parent() {
            std::fs::create_dir_all(parent).map_err(io_error)?;
        }
        let conn = Connection::open(&self.db_path).map_err(sql_error)?;
        conn.execute_batch("PRAGMA foreign_keys = ON;")
            .map_err(sql_error)?;
        Ok(conn)
    }

    fn write_bundle_tx(
        &self,
        tx: &Transaction<'_>,
        bundle: &PersistedTaskBundle,
    ) -> Result<(), ContractError> {
        let runtime_config_json =
            serde_json::to_string(&bundle.task.runtime_config).map_err(serde_error)?;
        let summary_snapshot_json =
            serde_json::to_string(&bundle.task.summary_snapshot).map_err(serde_error)?;
        let task_status = enum_to_db(&bundle.task.status)?;

        tx.execute(
            "INSERT INTO tasks (
                task_id, display_name, status, task_dir, created_at, updated_at,
                runtime_config_json, summary_snapshot_json, recovery_cursor, mirror_state
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
             ON CONFLICT(task_id) DO UPDATE SET
                display_name = excluded.display_name,
                status = excluded.status,
                task_dir = excluded.task_dir,
                created_at = excluded.created_at,
                updated_at = excluded.updated_at,
                runtime_config_json = excluded.runtime_config_json,
                summary_snapshot_json = excluded.summary_snapshot_json,
                recovery_cursor = excluded.recovery_cursor,
                mirror_state = excluded.mirror_state",
            params![
                bundle.task.task_id,
                bundle.task.display_name,
                task_status,
                bundle.task.task_dir,
                bundle.task.created_at,
                bundle.task.updated_at,
                runtime_config_json,
                summary_snapshot_json,
                bundle.task.recovery_cursor,
                bundle.mirror_state,
            ],
        )
        .map_err(sql_error)?;

        tx.execute(
            "DELETE FROM task_items WHERE task_id = ?1",
            params![bundle.task.task_id],
        )
        .map_err(sql_error)?;
        for item in &bundle.items {
            tx.execute(
                "INSERT INTO task_items (
                    item_id, task_id, seq_no, raw_input, normalized_doi, source_row_index,
                    state, retryable, retry_count, next_retry_at, failure_stage, failure_code,
                    failure_message, duplicate_of, canonical_item_id, metadata_path, pdf_path, source_path
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18)",
                params![
                    item.item_id,
                    item.task_id,
                    item.seq_no,
                    item.raw_input,
                    item.normalized_doi,
                    item.source_row_index,
                    enum_to_db(&item.state)?,
                    bool_to_int(item.retryable),
                    item.retry_count,
                    item.next_retry_at,
                    option_enum_to_db(item.failure_stage.as_ref())?,
                    option_enum_to_db(item.failure_code.as_ref())?,
                    item.failure_message,
                    item.duplicate_of,
                    item.canonical_item_id,
                    item.metadata_path,
                    item.pdf_path,
                    item.source_path,
                ],
            )
            .map_err(sql_error)?;
        }

        tx.execute(
            "DELETE FROM task_events WHERE task_id = ?1",
            params![bundle.task.task_id],
        )
        .map_err(sql_error)?;
        for event in &bundle.events {
            tx.execute(
                "INSERT INTO task_events (task_id, item_id, event_name, payload_json, occurred_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    event.task_id,
                    event.item_id,
                    event.event_name,
                    event.payload_json,
                    event.occurred_at,
                ],
            )
            .map_err(sql_error)?;
        }

        tx.execute(
            "DELETE FROM provider_attempts WHERE task_id = ?1",
            params![bundle.task.task_id],
        )
        .map_err(sql_error)?;
        for audit in &bundle.audits {
            tx.execute(
                "INSERT INTO provider_attempts (
                    attempt_id, task_id, item_id, provider_name, provider_kind, stage,
                    request_key, http_status, result_status, error_code, latency_ms,
                    attempt_no, budget_cost, started_at, finished_at
                 ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
                params![
                    audit.attempt_id,
                    audit.task_id,
                    audit.item_id,
                    audit.provider_name,
                    enum_to_db(&audit.provider_kind)?,
                    audit.stage,
                    audit.request_key,
                    audit.http_status,
                    audit.result_status,
                    option_enum_to_db(audit.error_code.as_ref())?,
                    audit.latency_ms,
                    audit.attempt_no,
                    audit.budget_cost,
                    audit.started_at,
                    audit.finished_at,
                ],
            )
            .map_err(sql_error)?;
        }

        Ok(())
    }
}

impl MigrationRepository for SqliteRepository {
    fn applied_version(&self) -> Result<u32, ContractError> {
        let conn = self.open_connection()?;
        let version = conn
            .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .map_err(sql_error)?;
        Ok(version)
    }

    fn migrate_to_latest(&self) -> Result<u32, ContractError> {
        let conn = self.open_connection()?;
        let current_version = conn
            .pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .map_err(sql_error)?;

        for migration in migrations() {
            if migration.version > current_version {
                let sql = std::fs::read_to_string(
                    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                        .join("../../migrations")
                        .join(migration.file_name),
                )
                .map_err(io_error)?;
                conn.execute_batch(&sql).map_err(sql_error)?;
            }
        }

        conn.pragma_query_value(None, "user_version", |row| row.get::<_, u32>(0))
            .map_err(sql_error)
    }
}

impl TaskRepository for SqliteRepository {
    fn create_task_snapshot(
        &self,
        task: &TaskRecord,
        items: &[TaskItemRecord],
    ) -> Result<(), ContractError> {
        self.save_task_bundle(&PersistedTaskBundle {
            task: task.clone(),
            items: items.to_vec(),
            events: Vec::new(),
            audits: Vec::new(),
            mirror_state: MIRROR_STATE_READY.to_string(),
        })
    }

    fn list_tasks(&self) -> Result<Vec<TaskListItem>, ContractError> {
        let conn = self.open_connection()?;
        let mut stmt = conn
            .prepare(
                "SELECT task_id, display_name, status, updated_at
                 FROM tasks
                 ORDER BY updated_at DESC, task_id DESC",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map([], |row| {
                Ok(TaskListItem {
                    task_id: row.get(0)?,
                    display_name: row.get(1)?,
                    status: row.get(2)?,
                    updated_at: row.get(3)?,
                })
            })
            .map_err(sql_error)?;
        collect_rows(rows)
    }

    fn get_task(&self, task_id: &str) -> Result<Option<TaskRecord>, ContractError> {
        let conn = self.open_connection()?;
        conn.query_row(
            "SELECT task_id, display_name, status, task_dir, created_at, updated_at,
                    runtime_config_json, summary_snapshot_json, recovery_cursor
             FROM tasks
             WHERE task_id = ?1",
            params![task_id],
            map_task_row,
        )
        .optional()
        .map_err(sql_error)
    }

    fn get_task_detail(&self, task_id: &str) -> Result<Option<TaskDetailResponse>, ContractError> {
        let task = self.get_task(task_id)?;
        let Some(task) = task else {
            return Ok(None);
        };

        let conn = self.open_connection()?;
        let mut stmt = conn
            .prepare(
                "SELECT item_id, task_id, seq_no, raw_input, normalized_doi, source_row_index,
                        state, retryable, retry_count, next_retry_at, failure_stage, failure_code,
                        failure_message, duplicate_of, canonical_item_id, metadata_path, pdf_path, source_path
                 FROM task_items
                 WHERE task_id = ?1
                 ORDER BY seq_no ASC",
            )
            .map_err(sql_error)?;
        let rows = stmt
            .query_map(params![task_id], map_item_row)
            .map_err(sql_error)?;
        let items = collect_rows(rows)?;
        Ok(Some(TaskDetailResponse { task, items }))
    }

    fn get_task_items(
        &self,
        task_id: &str,
        filter: &TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError> {
        let detail = self.get_task_detail(task_id)?.ok_or_else(|| {
            ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("task `{task_id}` was not found"),
            )
        })?;

        let items = detail
            .items
            .into_iter()
            .filter(|item| {
                filter.statuses.is_empty() || filter.statuses.contains(&item_state_name(item.state))
            })
            .filter(|item| {
                filter
                    .search
                    .as_ref()
                    .map(|search| {
                        item.raw_input.contains(search) || item.normalized_doi.contains(search)
                    })
                    .unwrap_or(true)
            })
            .collect::<Vec<_>>();

        Ok(GetTaskItemsResponse {
            task_id: task_id.to_string(),
            items,
        })
    }

    fn get_task_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError> {
        self.get_task(task_id)?.ok_or_else(|| {
            ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("task `{task_id}` was not found"),
            )
        })?;

        let conn = self.open_connection()?;
        let mut stmt = conn
            .prepare(
                "SELECT item_id, provider_name, stage, result_status, error_code, latency_ms, started_at
                 FROM provider_attempts
                 WHERE task_id = ?1
                 ORDER BY started_at ASC, attempt_id ASC",
            )
            .map_err(sql_error)?;
        let attempts = collect_rows(
            stmt.query_map(params![task_id], map_provider_attempt_view_row)
                .map_err(sql_error)?,
        )?;

        Ok(GetTaskProviderAttemptsResponse {
            task_id: task_id.to_string(),
            attempts,
        })
    }

    fn update_task(&self, task: &TaskRecord) -> Result<(), ContractError> {
        let existing = self.load_task_bundle(&task.task_id)?;
        let mut bundle = existing.unwrap_or(PersistedTaskBundle {
            task: task.clone(),
            items: Vec::new(),
            events: Vec::new(),
            audits: Vec::new(),
            mirror_state: MIRROR_STATE_READY.to_string(),
        });
        bundle.task = task.clone();
        self.save_task_bundle(&bundle)
    }

    fn upsert_task_item(&self, item: &TaskItemRecord) -> Result<(), ContractError> {
        let existing = self.load_task_bundle(&item.task_id)?;
        let Some(mut bundle) = existing else {
            return Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("task `{}` was not found", item.task_id),
            ));
        };
        if let Some(existing_item) = bundle
            .items
            .iter_mut()
            .find(|current| current.item_id == item.item_id)
        {
            *existing_item = item.clone();
        } else {
            bundle.items.push(item.clone());
            bundle.items.sort_by_key(|current| current.seq_no);
        }
        self.save_task_bundle(&bundle)
    }
}

impl TaskEventRepository for SqliteRepository {
    fn append_event(&self, event: &TaskEventEnvelope) -> Result<(), ContractError> {
        let conn = self.open_connection()?;
        conn.execute(
            "INSERT INTO task_events (task_id, item_id, event_name, payload_json, occurred_at)
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![
                event.task_id,
                event.item_id,
                event.event_name,
                event.payload_json,
                event.occurred_at,
            ],
        )
        .map_err(sql_error)?;
        Ok(())
    }
}

impl crate::storage::repository::ProviderAttemptRepository for SqliteRepository {
    fn append_attempt(&self, audit: &ProviderAttemptAudit) -> Result<(), ContractError> {
        let conn = self.open_connection()?;
        conn.execute(
            "INSERT INTO provider_attempts (
                attempt_id, task_id, item_id, provider_name, provider_kind, stage,
                request_key, http_status, result_status, error_code, latency_ms,
                attempt_no, budget_cost, started_at, finished_at
             ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15)",
            params![
                audit.attempt_id,
                audit.task_id,
                audit.item_id,
                audit.provider_name,
                enum_to_db(&audit.provider_kind)?,
                audit.stage,
                audit.request_key,
                audit.http_status,
                audit.result_status,
                option_enum_to_db(audit.error_code.as_ref())?,
                audit.latency_ms,
                audit.attempt_no,
                audit.budget_cost,
                audit.started_at,
                audit.finished_at,
            ],
        )
        .map_err(sql_error)?;
        Ok(())
    }
}

impl SettingsRepository for SqliteRepository {
    fn load_settings(&self) -> Result<Option<AppSettings>, ContractError> {
        let conn = self.open_connection()?;
        let raw = conn
            .query_row(
                "SELECT settings_json FROM app_settings WHERE settings_key = 'active'",
                [],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(sql_error)?;
        raw.map(|payload| serde_json::from_str(&payload).map_err(serde_error))
            .transpose()
    }

    fn save_settings(&self, settings: &AppSettings) -> Result<(), ContractError> {
        let conn = self.open_connection()?;
        let settings_json = serde_json::to_string(settings).map_err(serde_error)?;
        conn.execute(
            "INSERT INTO app_settings (settings_key, settings_json, updated_at)
             VALUES ('active', ?1, ?2)
             ON CONFLICT(settings_key) DO UPDATE SET
                settings_json = excluded.settings_json,
                updated_at = excluded.updated_at",
            params![settings_json, "1970-01-01T00:00:00Z"],
        )
        .map_err(sql_error)?;
        Ok(())
    }
}

impl TaskBundleRepository for SqliteRepository {
    fn save_task_bundle(&self, bundle: &PersistedTaskBundle) -> Result<(), ContractError> {
        let mut conn = self.open_connection()?;
        let tx = conn.transaction().map_err(sql_error)?;
        self.write_bundle_tx(&tx, bundle)?;
        tx.commit().map_err(sql_error)?;
        Ok(())
    }

    fn load_task_bundle(
        &self,
        task_id: &str,
    ) -> Result<Option<PersistedTaskBundle>, ContractError> {
        let conn = self.open_connection()?;
        let task_row = conn
            .query_row(
                "SELECT task_id, display_name, status, task_dir, created_at, updated_at,
                        runtime_config_json, summary_snapshot_json, recovery_cursor, mirror_state
                 FROM tasks
                 WHERE task_id = ?1",
                params![task_id],
                |row| Ok((map_task_row(row)?, row.get::<_, String>(9)?)),
            )
            .optional()
            .map_err(sql_error)?;
        let Some((task, mirror_state)) = task_row else {
            return Ok(None);
        };

        let mut item_stmt = conn
            .prepare(
                "SELECT item_id, task_id, seq_no, raw_input, normalized_doi, source_row_index,
                        state, retryable, retry_count, next_retry_at, failure_stage, failure_code,
                        failure_message, duplicate_of, canonical_item_id, metadata_path, pdf_path, source_path
                 FROM task_items
                 WHERE task_id = ?1
                 ORDER BY seq_no ASC",
            )
            .map_err(sql_error)?;
        let items = collect_rows(
            item_stmt
                .query_map(params![task_id], map_item_row)
                .map_err(sql_error)?,
        )?;

        let mut event_stmt = conn
            .prepare(
                "SELECT task_id, item_id, event_name, payload_json, occurred_at
                 FROM task_events
                 WHERE task_id = ?1
                 ORDER BY event_id ASC",
            )
            .map_err(sql_error)?;
        let events = collect_rows(
            event_stmt
                .query_map(params![task_id], map_event_row)
                .map_err(sql_error)?,
        )?;

        let mut audit_stmt = conn
            .prepare(
                "SELECT attempt_id, task_id, item_id, provider_name, provider_kind, stage,
                        request_key, http_status, result_status, error_code, latency_ms,
                        attempt_no, budget_cost, started_at, finished_at
                 FROM provider_attempts
                 WHERE task_id = ?1
                 ORDER BY started_at ASC, attempt_id ASC",
            )
            .map_err(sql_error)?;
        let audits = collect_rows(
            audit_stmt
                .query_map(params![task_id], map_audit_row)
                .map_err(sql_error)?,
        )?;

        Ok(Some(PersistedTaskBundle {
            task,
            items,
            events,
            audits,
            mirror_state,
        }))
    }

    fn set_task_mirror_state(
        &self,
        task_id: &str,
        mirror_state: &str,
    ) -> Result<(), ContractError> {
        let conn = self.open_connection()?;
        conn.execute(
            "UPDATE tasks SET mirror_state = ?2 WHERE task_id = ?1",
            params![task_id, mirror_state],
        )
        .map_err(sql_error)?;
        Ok(())
    }
}

fn map_task_row(row: &Row<'_>) -> rusqlite::Result<TaskRecord> {
    Ok(TaskRecord {
        task_id: row.get(0)?,
        display_name: row.get(1)?,
        status: enum_from_db(&row.get::<_, String>(2)?).map_err(to_sql_conversion_err)?,
        task_dir: row.get(3)?,
        created_at: row.get(4)?,
        updated_at: row.get(5)?,
        runtime_config: json_from_db(&row.get::<_, String>(6)?).map_err(to_sql_conversion_err)?,
        summary_snapshot: json_from_db(&row.get::<_, String>(7)?).map_err(to_sql_conversion_err)?,
        recovery_cursor: row.get(8)?,
    })
}

fn map_item_row(row: &Row<'_>) -> rusqlite::Result<TaskItemRecord> {
    Ok(TaskItemRecord {
        item_id: row.get(0)?,
        task_id: row.get(1)?,
        seq_no: row.get(2)?,
        raw_input: row.get(3)?,
        normalized_doi: row.get(4)?,
        source_row_index: row.get(5)?,
        state: enum_from_db(&row.get::<_, String>(6)?).map_err(to_sql_conversion_err)?,
        retryable: row.get::<_, i64>(7)? != 0,
        retry_count: row.get(8)?,
        next_retry_at: row.get(9)?,
        failure_stage: option_enum_from_db(row.get::<_, Option<String>>(10)?)
            .map_err(to_sql_conversion_err)?,
        failure_code: option_enum_from_db(row.get::<_, Option<String>>(11)?)
            .map_err(to_sql_conversion_err)?,
        failure_message: row.get(12)?,
        duplicate_of: row.get(13)?,
        canonical_item_id: row.get(14)?,
        metadata_path: row.get(15)?,
        pdf_path: row.get(16)?,
        source_path: row.get(17)?,
    })
}

fn map_event_row(row: &Row<'_>) -> rusqlite::Result<TaskEventEnvelope> {
    Ok(TaskEventEnvelope {
        task_id: row.get(0)?,
        item_id: row.get(1)?,
        event_name: row.get(2)?,
        payload_json: row.get(3)?,
        occurred_at: row.get(4)?,
    })
}

fn map_provider_attempt_view_row(row: &Row<'_>) -> rusqlite::Result<TaskProviderAttemptView> {
    Ok(TaskProviderAttemptView {
        item_id: row.get(0)?,
        provider_name: row.get(1)?,
        stage: row.get(2)?,
        result_status: row.get(3)?,
        error_code: option_enum_from_db(row.get::<_, Option<String>>(4)?)
            .map_err(to_sql_conversion_err)?,
        latency_ms: row.get(5)?,
        created_at: row.get(6)?,
    })
}

fn map_audit_row(row: &Row<'_>) -> rusqlite::Result<ProviderAttemptAudit> {
    Ok(ProviderAttemptAudit {
        attempt_id: row.get(0)?,
        task_id: row.get(1)?,
        item_id: row.get(2)?,
        provider_name: row.get(3)?,
        provider_kind: enum_from_db(&row.get::<_, String>(4)?).map_err(to_sql_conversion_err)?,
        stage: row.get(5)?,
        request_key: row.get(6)?,
        http_status: row.get(7)?,
        result_status: row.get(8)?,
        error_code: option_enum_from_db(row.get::<_, Option<String>>(9)?)
            .map_err(to_sql_conversion_err)?,
        latency_ms: row.get(10)?,
        attempt_no: row.get(11)?,
        budget_cost: row.get(12)?,
        started_at: row.get(13)?,
        finished_at: row.get(14)?,
    })
}

fn collect_rows<T, F>(rows: rusqlite::MappedRows<'_, F>) -> Result<Vec<T>, ContractError>
where
    F: FnMut(&Row<'_>) -> rusqlite::Result<T>,
{
    rows.collect::<Result<Vec<_>, _>>().map_err(sql_error)
}

fn enum_to_db<T: Serialize>(value: &T) -> Result<String, ContractError> {
    match serde_json::to_value(value).map_err(serde_error)? {
        Value::String(text) => Ok(text),
        other => serde_json::to_string(&other).map_err(serde_error),
    }
}

fn option_enum_to_db<T: Serialize>(value: Option<&T>) -> Result<Option<String>, ContractError> {
    value.map(enum_to_db).transpose()
}

fn enum_from_db<T: DeserializeOwned>(text: &str) -> Result<T, ContractError> {
    serde_json::from_value(Value::String(text.to_string())).map_err(serde_error)
}

fn option_enum_from_db<T: DeserializeOwned>(
    text: Option<String>,
) -> Result<Option<T>, ContractError> {
    text.map(|value| enum_from_db(&value)).transpose()
}

fn json_from_db<T: DeserializeOwned>(text: &str) -> Result<T, ContractError> {
    serde_json::from_str(text).map_err(serde_error)
}

fn item_state_name(state: ItemState) -> String {
    enum_to_db(&state).unwrap_or_else(|_| "unknown".to_string())
}

fn bool_to_int(value: bool) -> i64 {
    if value {
        1
    } else {
        0
    }
}

fn sql_error(error: rusqlite::Error) -> ContractError {
    ContractError::new(
        FailureCode::InternalError,
        FailureStage::StorageMirror,
        format!("sqlite error: {error}"),
    )
}

fn io_error(error: std::io::Error) -> ContractError {
    ContractError::new(
        FailureCode::MirrorWriteFailed,
        FailureStage::StorageMirror,
        format!("filesystem error: {error}"),
    )
}

fn serde_error(error: serde_json::Error) -> ContractError {
    ContractError::new(
        FailureCode::InternalError,
        FailureStage::StorageMirror,
        format!("serialization error: {error}"),
    )
}

fn to_sql_conversion_err(error: ContractError) -> rusqlite::Error {
    rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(error))
}
