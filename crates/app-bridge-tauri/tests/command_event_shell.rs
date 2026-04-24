use app_bridge_tauri::commands::settings::{
    run_get_settings, run_save_settings, run_test_llm_provider,
};
use app_bridge_tauri::commands::tasks::{
    run_create_task, run_get_task_detail, run_get_task_items, run_get_task_provider_attempts,
    run_list_tasks, run_retry_items, run_start_task, run_stop_task,
};
use app_bridge_tauri::platform::PathArbiter;
use paperdesk_core::{
    ContractError, CoreFacade, CreateTaskPayload, CreateTaskResponse, GetTaskItemsResponse,
    GetTaskProviderAttemptsResponse, HealthCheckResult, RetryItemsPayload, SettingsPayload,
    SettingsResponse, TaskApplicationService, TaskDetailResponse, TaskFilter, TaskItemRecord,
    TaskListItem, TaskProviderAttemptView, TaskRecord, TaskRuntimeConfig, TaskStatus,
    TaskSummarySnapshot, TestLlmProviderPayload, TestLlmProviderResponse,
};
use std::path::Path;
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct MockTaskService {
    created: Mutex<Vec<CreateTaskPayload>>,
}

impl TaskApplicationService for MockTaskService {
    fn create_task(&self, payload: CreateTaskPayload) -> Result<CreateTaskResponse, ContractError> {
        self.created.lock().expect("lock").push(payload);
        Ok(CreateTaskResponse {
            task_id: "task_mock_001".to_string(),
            status: "draft".to_string(),
        })
    }

    fn start_task(&self, _task_id: &str) -> Result<(), ContractError> {
        Ok(())
    }

    fn stop_task(&self, _task_id: &str) -> Result<(), ContractError> {
        Ok(())
    }

    fn retry_items(&self, _task_id: &str, _item_ids: Vec<String>) -> Result<(), ContractError> {
        Ok(())
    }

    fn list_tasks(&self) -> Result<Vec<TaskListItem>, ContractError> {
        Ok(vec![TaskListItem {
            task_id: "task_mock_001".to_string(),
            display_name: "mock".to_string(),
            status: "draft".to_string(),
            updated_at: "2026-04-22T00:00:00Z".to_string(),
        }])
    }

    fn get_task_detail(&self, task_id: &str) -> Result<TaskDetailResponse, ContractError> {
        Ok(TaskDetailResponse {
            task: TaskRecord {
                task_id: task_id.to_string(),
                display_name: "mock".to_string(),
                status: TaskStatus::Draft,
                task_dir: "D:\\paperdesk\\tasks\\task_mock_001".to_string(),
                created_at: "2026-04-22T00:00:00Z".to_string(),
                updated_at: "2026-04-22T00:00:00Z".to_string(),
                runtime_config: TaskRuntimeConfig {
                    metadata_concurrency: 4,
                    download_concurrency: 2,
                    metadata_timeout_secs: 15,
                    download_timeout_secs: 90,
                    retry_limit: 2,
                },
                summary_snapshot: TaskSummarySnapshot {
                    total_items: 1,
                    completed_items: 0,
                    partial_success_items: 0,
                    failed_items: 0,
                    cancelled_items: 0,
                    duplicate_items: 0,
                },
                recovery_cursor: None,
            },
            items: vec![TaskItemRecord {
                item_id: "item_001".to_string(),
                task_id: task_id.to_string(),
                seq_no: 1,
                raw_input: "10.1000/mock".to_string(),
                normalized_doi: "10.1000/mock".to_string(),
                source_row_index: 1,
                state: paperdesk_core::ItemState::Pending,
                retryable: true,
                retry_count: 0,
                next_retry_at: None,
                failure_stage: None,
                failure_code: None,
                failure_message: None,
                duplicate_of: None,
                canonical_item_id: None,
                metadata_path: Some("items\\001\\metadata.json".to_string()),
                pdf_path: None,
                source_path: Some("items\\001\\source.json".to_string()),
            }],
        })
    }

    fn get_task_items(
        &self,
        task_id: &str,
        _filter: TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError> {
        Ok(GetTaskItemsResponse {
            task_id: task_id.to_string(),
            items: Vec::new(),
        })
    }

    fn get_task_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError> {
        Ok(GetTaskProviderAttemptsResponse {
            task_id: task_id.to_string(),
            attempts: vec![TaskProviderAttemptView {
                item_id: "item_001".to_string(),
                provider_name: "crossref".to_string(),
                stage: "resolve_metadata".to_string(),
                result_status: "ok".to_string(),
                error_code: None,
                latency_ms: 12,
                created_at: "2026-04-22T00:00:00Z".to_string(),
            }],
        })
    }
}

#[derive(Default)]
struct MockSettingsService;

impl paperdesk_core::SettingsApplicationService for MockSettingsService {
    fn get_settings(&self) -> Result<SettingsResponse, ContractError> {
        Ok(SettingsResponse {
            settings: paperdesk_core::application::default_app_settings(std::path::Path::new(
                "D:\\paperdesk",
            )),
        })
    }

    fn save_settings(&self, payload: SettingsPayload) -> Result<SettingsResponse, ContractError> {
        Ok(SettingsResponse {
            settings: paperdesk_core::AppSettings {
                workspace_root: payload.workspace_root,
                tasks_root: payload.tasks_root,
                db_path: payload.db_path,
                metadata_concurrency_default: payload.metadata_concurrency_default,
                download_concurrency_default: payload.download_concurrency_default,
                metadata_timeout_secs: payload.metadata_timeout_secs,
                download_timeout_secs: payload.download_timeout_secs,
                retry_limit_default: payload.retry_limit_default,
                provider_profiles: Vec::new(),
                llm_provider_config: paperdesk_core::LlmProviderConfig {
                    base_url: payload.llm_provider_config.base_url,
                    api_key: payload.llm_provider_config.api_key,
                    model_name: payload.llm_provider_config.model_name,
                    timeout_secs: payload.llm_provider_config.timeout_secs,
                    enabled: payload.llm_provider_config.enabled,
                },
            },
        })
    }
}

#[derive(Default)]
struct MockDiagnosticsService;

impl paperdesk_core::ProviderDiagnosticsService for MockDiagnosticsService {
    fn test_llm_provider(
        &self,
        _payload: TestLlmProviderPayload,
    ) -> Result<TestLlmProviderResponse, ContractError> {
        Ok(TestLlmProviderResponse {
            result: HealthCheckResult {
                ok: true,
                provider_name: "mock-llm".to_string(),
                checked_at: "2026-04-22T00:00:00Z".to_string(),
                message: "mock ok".to_string(),
            },
        })
    }
}

fn mock_facade() -> CoreFacade {
    CoreFacade::new(
        Arc::new(MockTaskService::default()),
        Arc::new(MockSettingsService),
        Arc::new(MockDiagnosticsService),
    )
}

#[test]
fn command_shell_routes_to_mock_core() {
    let facade = mock_facade();

    let created = run_create_task(
        &facade,
        CreateTaskPayload {
            display_name: "mock".to_string(),
            input_source_type: "multiline_text".to_string(),
            raw_input_lines: vec!["10.1000/mock".to_string()],
            import_file_name: None,
            runtime_config_override: None,
        },
    )
    .expect("create task should succeed");
    assert_eq!(created.task_id, "task_mock_001");

    let listed = run_list_tasks(&facade).expect("list tasks should succeed");
    assert_eq!(listed.len(), 1);

    let detail = run_get_task_detail(&facade, "task_mock_001").expect("detail should load");
    assert_eq!(detail.items.len(), 1);

    run_start_task(&facade, "task_mock_001").expect("start should succeed");
    run_stop_task(&facade, "task_mock_001").expect("stop should succeed");
    run_retry_items(
        &facade,
        RetryItemsPayload {
            task_id: "task_mock_001".to_string(),
            item_ids: vec!["item_001".to_string()],
        },
    )
    .expect("retry should succeed");
    run_get_task_items(
        &facade,
        "task_mock_001",
        TaskFilter {
            statuses: Vec::new(),
            search: None,
        },
    )
    .expect("items should load");
    let attempts = run_get_task_provider_attempts(&facade, "task_mock_001")
        .expect("provider attempts should load");
    assert_eq!(attempts.attempts.len(), 1);
}

#[test]
fn settings_shell_routes_to_mock_core() {
    let facade = mock_facade();

    let settings = run_get_settings(&facade).expect("settings should load");
    assert!(settings.settings.tasks_root.ends_with("\\tasks"));

    let saved = run_save_settings(
        &facade,
        SettingsPayload {
            workspace_root: "D:\\paperdesk".to_string(),
            tasks_root: "D:\\paperdesk\\tasks".to_string(),
            db_path: "D:\\paperdesk\\data\\paperdesk.sqlite3".to_string(),
            metadata_concurrency_default: 4,
            download_concurrency_default: 2,
            metadata_timeout_secs: 15,
            download_timeout_secs: 90,
            retry_limit_default: 2,
            provider_profiles: Vec::new(),
            llm_provider_config: paperdesk_core::LlmProviderSettingsInput {
                base_url: "http://127.0.0.1:1234/v1".to_string(),
                api_key: None,
                model_name: "local-model".to_string(),
                timeout_secs: 30,
                enabled: true,
            },
        },
    )
    .expect("settings should save");
    assert_eq!(saved.settings.workspace_root, "D:\\paperdesk");

    let health = run_test_llm_provider(
        &facade,
        TestLlmProviderPayload {
            base_url: "http://127.0.0.1:1234/v1".to_string(),
            api_key: None,
            model_name: "local-model".to_string(),
            timeout_secs: 30,
        },
    )
    .expect("health check should succeed");
    assert!(health.result.ok);
}

#[test]
fn open_task_dir_is_guarded_by_managed_root() {
    let allowed = PathArbiter::ensure_task_dir(
        Path::new("D:\\paperdesk\\tasks\\task_mock_001"),
        Path::new("D:\\paperdesk\\tasks"),
    )
    .expect("managed task dir should be allowed");
    assert!(allowed.ends_with("task_mock_001"));

    let rejected = PathArbiter::ensure_task_dir(
        Path::new("D:\\other\\task_mock_001"),
        Path::new("D:\\paperdesk\\tasks"),
    );
    assert!(rejected.is_err());
}
