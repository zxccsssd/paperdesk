use super::AppRuntime;
use crate::event_bus::{serialize_event, CoreEvent};
use crate::input_parser::{
    InputParser, ParsedInputItem, INPUT_SOURCE_CSV, INPUT_SOURCE_MULTILINE_TEXT,
};
use crate::state_machine::ItemStateMachine;
use crate::storage::paths::{format_item_id, format_item_seq, TaskPaths};
use crate::storage::repository::{
    PersistedTaskBundle, TaskBundleRepository, TaskRepository, MIRROR_STATE_READY,
};
use crate::storage::writer::{FixedDualWriteCoordinator, TaskWriteBundle};
use crate::summary::SummaryAggregator;
use crate::task_engine::{build_task_write_bundle, ExecuteTaskRequest, TaskControl};
use crate::{
    ContractError, CreateTaskPayload, CreateTaskResponse, FailureCode, FailureStage,
    GetTaskItemsResponse, GetTaskProviderAttemptsResponse, ItemState, TaskApplicationService,
    TaskDetailResponse, TaskFilter, TaskItemRecord, TaskLogBatchEvent, TaskLogEntry, TaskRecord,
    TaskRuntimeConfig, TaskStatus,
};
use std::fs;
use std::path::Path;
use std::thread;

#[derive(Clone)]
pub struct RuntimeTaskApplicationService {
    runtime: AppRuntime,
}

impl RuntimeTaskApplicationService {
    pub fn new(runtime: AppRuntime) -> Self {
        Self { runtime }
    }
}

impl TaskApplicationService for RuntimeTaskApplicationService {
    fn create_task(&self, payload: CreateTaskPayload) -> Result<CreateTaskResponse, ContractError> {
        let settings = self.runtime.current_settings()?;
        let parser = InputParser;
        let parsed = parser.parse(&payload)?;

        let task_id = generate_task_id();
        let timestamp = crate::iso8601_utc_from_epoch_ms(crate::current_epoch_ms());
        let runtime_config = resolve_runtime_config(&settings, &payload);
        let task_paths = TaskPaths::new(&settings.tasks_root, &task_id);

        write_input_files(&task_paths, &payload)?;

        let items = parsed
            .items
            .iter()
            .map(|item| build_draft_item(&task_id, item))
            .collect::<Vec<_>>();

        let task = TaskRecord {
            task_id: task_id.clone(),
            display_name: payload.display_name,
            status: TaskStatus::Draft,
            task_dir: task_paths.task_dir().to_string_lossy().into_owned(),
            created_at: timestamp.clone(),
            updated_at: timestamp,
            runtime_config,
            summary_snapshot: SummaryAggregator::snapshot(&items),
            recovery_cursor: None,
        };

        persist_snapshot(
            self.runtime.repository(),
            &settings.tasks_root,
            PersistedTaskBundle {
                task: task.clone(),
                items,
                events: Vec::new(),
                audits: Vec::new(),
                mirror_state: MIRROR_STATE_READY.to_string(),
            },
        )?;

        Ok(CreateTaskResponse {
            task_id,
            status: task_status_name(task.status).to_string(),
        })
    }

    fn start_task(&self, task_id: &str) -> Result<(), ContractError> {
        if self.runtime.running_task(task_id).is_some() {
            return Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("task `{task_id}` is already running"),
            ));
        }

        let settings = self.runtime.current_settings()?;
        let mut bundle = self
            .runtime
            .repository()
            .load_task_bundle(task_id)?
            .ok_or_else(|| task_not_found(task_id))?;

        let payload = read_task_payload(&bundle, &settings.tasks_root)?;
        let updated_at = crate::iso8601_utc_from_epoch_ms(crate::current_epoch_ms());
        bundle.task.status = TaskStatus::Running;
        bundle.task.updated_at = updated_at.clone();
        persist_snapshot(
            self.runtime.repository(),
            &settings.tasks_root,
            bundle.clone(),
        )?;

        let running = self.runtime.register_running_task(task_id.to_string())?;
        let runtime = self.runtime.clone();
        let task_id_owned = task_id.to_string();

        thread::spawn(move || {
            let signal = running.signal();
            let request = ExecuteTaskRequest {
                task_id: bundle.task.task_id.clone(),
                display_name: bundle.task.display_name.clone(),
                tasks_root: settings.tasks_root.clone(),
                created_at: bundle.task.created_at.clone(),
                updated_at: crate::iso8601_utc_from_epoch_ms(crate::current_epoch_ms()),
                payload,
                runtime_config: bundle.task.runtime_config.clone(),
                control: TaskControl {
                    stop_after_item_seq: None,
                    now_ms: crate::current_epoch_ms(),
                    retry_delay_ms: 1_000,
                    stop_requested: Some(signal),
                },
            };

            let execution = runtime
                .task_executor()
                .execute_task(settings.clone(), request);
            match execution {
                Ok((report, artifacts)) => {
                    let result =
                        build_task_write_bundle(&report, &artifacts).and_then(|write_bundle| {
                            FixedDualWriteCoordinator::new(runtime.repository_clone())
                                .persist(Path::new(&settings.tasks_root), &write_bundle)?;
                            runtime.event_sink().publish_all(&report.events)?;
                            Ok(())
                        });

                    if let Err(error) = result {
                        let _ = persist_task_failure(
                            &runtime,
                            &settings.tasks_root,
                            &task_id_owned,
                            &error,
                        );
                    }
                }
                Err(error) => {
                    let _ = persist_task_failure(
                        &runtime,
                        &settings.tasks_root,
                        &task_id_owned,
                        &error,
                    );
                }
            }

            runtime.clear_running_task(&task_id_owned);
        });

        Ok(())
    }

    fn stop_task(&self, task_id: &str) -> Result<(), ContractError> {
        let settings = self.runtime.current_settings()?;
        let mut bundle = self
            .runtime
            .repository()
            .load_task_bundle(task_id)?
            .ok_or_else(|| task_not_found(task_id))?;

        if let Some(running) = self.runtime.running_task(task_id) {
            running.request_stop();
        }

        bundle.task.status = TaskStatus::Stopping;
        bundle.task.updated_at = crate::iso8601_utc_from_epoch_ms(crate::current_epoch_ms());
        persist_snapshot(self.runtime.repository(), &settings.tasks_root, bundle)?;
        Ok(())
    }

    fn retry_items(&self, task_id: &str, item_ids: Vec<String>) -> Result<(), ContractError> {
        if self.runtime.running_task(task_id).is_some() {
            return Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("task `{task_id}` is running and cannot be retried"),
            ));
        }

        let settings = self.runtime.current_settings()?;
        let mut bundle = self
            .runtime
            .repository()
            .load_task_bundle(task_id)?
            .ok_or_else(|| task_not_found(task_id))?;

        let mut matched = 0usize;
        for item in &mut bundle.items {
            if item_ids.iter().any(|item_id| item_id == &item.item_id) {
                matched += 1;
                reset_item_for_retry(item);
            }
        }

        if matched == 0 {
            return Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("no retryable items matched task `{task_id}`"),
            ));
        }

        bundle.task.status = TaskStatus::Queued;
        bundle.task.updated_at = crate::iso8601_utc_from_epoch_ms(crate::current_epoch_ms());
        bundle.task.summary_snapshot = SummaryAggregator::snapshot(&bundle.items);
        persist_snapshot(self.runtime.repository(), &settings.tasks_root, bundle)?;
        Ok(())
    }

    fn list_tasks(&self) -> Result<Vec<crate::TaskListItem>, ContractError> {
        self.runtime.repository().list_tasks()
    }

    fn get_task_detail(&self, task_id: &str) -> Result<TaskDetailResponse, ContractError> {
        self.runtime
            .repository()
            .get_task_detail(task_id)?
            .ok_or_else(|| task_not_found(task_id))
    }

    fn get_task_items(
        &self,
        task_id: &str,
        filter: TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError> {
        self.runtime.repository().get_task_items(task_id, &filter)
    }

    fn get_task_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError> {
        self.runtime
            .repository()
            .get_task_provider_attempts(task_id)
    }
}

fn generate_task_id() -> String {
    format!("task_{}", crate::current_epoch_ms())
}

fn resolve_runtime_config(
    settings: &crate::AppSettings,
    payload: &CreateTaskPayload,
) -> TaskRuntimeConfig {
    let override_config = payload.runtime_config_override.as_ref();
    TaskRuntimeConfig {
        metadata_concurrency: override_config
            .and_then(|config| config.metadata_concurrency)
            .unwrap_or(settings.metadata_concurrency_default)
            .max(1),
        download_concurrency: override_config
            .and_then(|config| config.download_concurrency)
            .unwrap_or(settings.download_concurrency_default)
            .max(1),
        metadata_timeout_secs: override_config
            .and_then(|config| config.metadata_timeout_secs)
            .unwrap_or(settings.metadata_timeout_secs)
            .max(1),
        download_timeout_secs: override_config
            .and_then(|config| config.download_timeout_secs)
            .unwrap_or(settings.download_timeout_secs)
            .max(1),
        retry_limit: override_config
            .and_then(|config| config.retry_limit)
            .unwrap_or(settings.retry_limit_default)
            .max(1),
    }
}

fn build_draft_item(task_id: &str, parsed: &ParsedInputItem) -> TaskItemRecord {
    TaskItemRecord {
        item_id: format_item_id(task_id, parsed.source_row_index),
        task_id: task_id.to_string(),
        seq_no: parsed.source_row_index,
        raw_input: parsed.raw_input.clone(),
        normalized_doi: parsed.normalized_doi.clone(),
        source_row_index: parsed.source_row_index,
        state: ItemState::Pending,
        retryable: true,
        retry_count: 0,
        next_retry_at: None,
        failure_stage: None,
        failure_code: None,
        failure_message: None,
        duplicate_of: None,
        canonical_item_id: None,
        metadata_path: Some(format!(
            "items\\{}\\metadata.json",
            format_item_seq(parsed.source_row_index)
        )),
        pdf_path: None,
        source_path: Some(format!(
            "items\\{}\\source.json",
            format_item_seq(parsed.source_row_index)
        )),
    }
}

fn write_input_files(
    task_paths: &TaskPaths,
    payload: &CreateTaskPayload,
) -> Result<(), ContractError> {
    fs::create_dir_all(task_paths.input_dir()).map_err(io_error)?;
    let content = payload.raw_input_lines.join("\n");
    match payload
        .input_source_type
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        INPUT_SOURCE_CSV => fs::write(task_paths.import_csv(), content).map_err(io_error)?,
        _ => fs::write(task_paths.original_input_txt(), content).map_err(io_error)?,
    }
    Ok(())
}

fn read_task_payload(
    bundle: &PersistedTaskBundle,
    tasks_root: &str,
) -> Result<CreateTaskPayload, ContractError> {
    let task_paths = TaskPaths::new(tasks_root, bundle.task.task_id.clone());
    let csv_path = task_paths.import_csv();
    let text_path = task_paths.original_input_txt();

    if csv_path.exists() {
        let raw = fs::read_to_string(&csv_path).map_err(io_error)?;
        return Ok(CreateTaskPayload {
            display_name: bundle.task.display_name.clone(),
            input_source_type: INPUT_SOURCE_CSV.to_string(),
            raw_input_lines: raw.lines().map(str::to_string).collect(),
            import_file_name: Some("import.csv".to_string()),
            runtime_config_override: None,
        });
    }

    if text_path.exists() {
        let raw = fs::read_to_string(&text_path).map_err(io_error)?;
        return Ok(CreateTaskPayload {
            display_name: bundle.task.display_name.clone(),
            input_source_type: INPUT_SOURCE_MULTILINE_TEXT.to_string(),
            raw_input_lines: raw.lines().map(str::to_string).collect(),
            import_file_name: Some("original_input.txt".to_string()),
            runtime_config_override: None,
        });
    }

    Ok(CreateTaskPayload {
        display_name: bundle.task.display_name.clone(),
        input_source_type: INPUT_SOURCE_MULTILINE_TEXT.to_string(),
        raw_input_lines: bundle
            .items
            .iter()
            .map(|item| item.raw_input.clone())
            .collect(),
        import_file_name: None,
        runtime_config_override: None,
    })
}

fn persist_snapshot(
    repository: &crate::storage::repository::SqliteRepository,
    tasks_root: &str,
    bundle: PersistedTaskBundle,
) -> Result<(), ContractError> {
    FixedDualWriteCoordinator::new((*repository).clone()).persist(
        Path::new(tasks_root),
        &TaskWriteBundle::from_snapshot(bundle),
    )
}

fn persist_task_failure(
    runtime: &AppRuntime,
    tasks_root: &str,
    task_id: &str,
    error: &ContractError,
) -> Result<(), ContractError> {
    let Some(mut bundle) = runtime.repository().load_task_bundle(task_id)? else {
        return Err(task_not_found(task_id));
    };

    let occurred_at = crate::iso8601_utc_from_epoch_ms(crate::current_epoch_ms());
    bundle.task.status = if runtime
        .running_task(task_id)
        .map(|running| running.is_stop_requested())
        .unwrap_or(false)
    {
        TaskStatus::Cancelled
    } else {
        TaskStatus::Failed
    };
    bundle.task.updated_at = occurred_at.clone();

    let log_event = CoreEvent::TaskLogBatch(TaskLogBatchEvent {
        task_id: task_id.to_string(),
        entries: vec![TaskLogEntry {
            level: crate::LogLevel::Error,
            stage: "task_runtime".to_string(),
            message: error.message.clone(),
            occurred_at: occurred_at.clone(),
        }],
    });
    let serialized = serialize_event(&log_event)?;
    bundle
        .events
        .push(crate::storage::repository::TaskEventEnvelope {
            task_id: task_id.to_string(),
            item_id: None,
            event_name: serialized.event_name.to_string(),
            payload_json: serialized.payload_json,
            occurred_at,
        });

    persist_snapshot(runtime.repository(), tasks_root, bundle)?;
    runtime.event_sink().publish(&log_event)?;
    Ok(())
}

fn reset_item_for_retry(item: &mut TaskItemRecord) {
    let resume_state = item
        .failure_stage
        .map(ItemStateMachine::resume_state_for_retry)
        .unwrap_or(ItemState::Pending);
    let _ = ItemStateMachine::transition(
        item,
        resume_state,
        Some("item queued for retry".to_string()),
    );
    item.retryable = true;
    item.next_retry_at = None;
    item.failure_stage = None;
    item.failure_code = None;
    item.failure_message = None;
    if item.state != ItemState::Pending {
        let _ = ItemStateMachine::transition(
            item,
            ItemState::Pending,
            Some("item reset to pending".to_string()),
        );
    }
}

fn task_not_found(task_id: &str) -> ContractError {
    ContractError::new(
        FailureCode::InternalError,
        FailureStage::Unknown,
        format!("task `{task_id}` was not found"),
    )
}

fn task_status_name(status: TaskStatus) -> &'static str {
    match status {
        TaskStatus::Draft => "draft",
        TaskStatus::Queued => "queued",
        TaskStatus::Running => "running",
        TaskStatus::Stopping => "stopping",
        TaskStatus::Cancelled => "cancelled",
        TaskStatus::Completed => "completed",
        TaskStatus::CompletedWithFailures => "completed_with_failures",
        TaskStatus::Failed => "failed",
    }
}

fn io_error(error: std::io::Error) -> ContractError {
    ContractError::new(
        FailureCode::MirrorWriteFailed,
        FailureStage::StorageMirror,
        format!("filesystem error: {error}"),
    )
}
