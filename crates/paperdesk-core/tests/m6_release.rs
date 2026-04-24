mod common;

use common::temp_dir;
use paperdesk_core::application::{AppRuntime, EventSink, TaskExecutor};
use paperdesk_core::event_bus::CoreEvent;
use paperdesk_core::storage::repository::{
    MigrationRepository, SettingsRepository, SqliteRepository,
};
use paperdesk_core::task_engine::{
    ExecuteTaskRequest, TaskExecutionArtifacts, TaskExecutionReport,
};
use paperdesk_core::{
    AppSettings, ContractError, CreateTaskPayload, HealthCheckResult, LlmInvokeRequest,
    LlmInvokeResponse, LlmProvider, LlmProviderConfig, PaperdeskCore, ProviderProfile,
};
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

#[derive(Debug, Clone, Copy)]
struct M6NoopTaskExecutor;

impl TaskExecutor for M6NoopTaskExecutor {
    fn execute_task(
        &self,
        _settings: AppSettings,
        _request: ExecuteTaskRequest,
    ) -> Result<(TaskExecutionReport, TaskExecutionArtifacts), ContractError> {
        panic!("offline M6 smoke must not start the provider runner")
    }
}

#[derive(Debug, Clone, Copy)]
struct M6NoopLlmProvider;

impl LlmProvider for M6NoopLlmProvider {
    fn health_check(&self, _config: LlmProviderConfig) -> Result<HealthCheckResult, ContractError> {
        Ok(HealthCheckResult {
            ok: true,
            provider_name: "m6-noop".to_string(),
            checked_at: "2026-04-23T00:00:00Z".to_string(),
            message: "offline smoke".to_string(),
        })
    }

    fn invoke(&self, _request: LlmInvokeRequest) -> Result<LlmInvokeResponse, ContractError> {
        panic!("offline M6 smoke must not invoke LLM")
    }
}

#[test]
fn m6_first_start_initializes_workspace_and_persists_default_settings() {
    let workspace = temp_dir("m6_first_start");
    let runtime = m6_runtime(&workspace);

    assert!(workspace.join("data").join("paperdesk.sqlite3").exists());
    assert!(workspace.join("tasks").is_dir());

    let settings = runtime
        .repository()
        .load_settings()
        .expect("settings should load")
        .expect("default settings should be persisted on first start");
    let expected_tasks_root = workspace.join("tasks");
    let expected_db_path = workspace.join("data").join("paperdesk.sqlite3");
    assert_eq!(Path::new(&settings.workspace_root), workspace.as_path());
    assert_eq!(
        Path::new(&settings.tasks_root),
        expected_tasks_root.as_path()
    );
    assert_eq!(Path::new(&settings.db_path), expected_db_path.as_path());
    let arxiv = settings
        .provider_profiles
        .iter()
        .find(|profile| profile.provider_name == "arxiv")
        .expect("default settings should include the arxiv provider profile");
    assert!(arxiv.enabled);
    assert_eq!(arxiv.max_concurrency, 1);
    assert_eq!(arxiv.min_request_interval_ms, 3_000);
}

#[test]
fn m6_second_start_keeps_existing_settings_and_creates_configured_dirs() {
    let workspace = temp_dir("m6_second_start");
    let repository = SqliteRepository::new(workspace.join("data").join("paperdesk.sqlite3"));
    let custom_tasks_root = workspace.join("custom-tasks");
    let custom_db_path = workspace.join("custom-data").join("paperdesk.sqlite3");

    let mut custom_settings = paperdesk_core::application::default_app_settings(&workspace);
    custom_settings.tasks_root = custom_tasks_root.to_string_lossy().into_owned();
    custom_settings.db_path = custom_db_path.to_string_lossy().into_owned();
    custom_settings.metadata_concurrency_default = 7;
    custom_settings.provider_profiles = vec![provider_profile_with_marker()];
    repository
        .migrate_to_latest()
        .expect("migrations should apply before seeding settings");
    repository
        .save_settings(&custom_settings)
        .expect("custom settings should seed");

    let runtime = build_runtime(workspace.clone(), repository);
    let loaded = runtime
        .repository()
        .load_settings()
        .expect("settings should load")
        .expect("settings should still exist");

    assert_eq!(loaded.metadata_concurrency_default, 7);
    assert_eq!(
        loaded.provider_profiles[0].contact_email.as_deref(),
        Some("m6@example.com")
    );
    let arxiv = loaded
        .provider_profiles
        .iter()
        .find(|profile| profile.provider_name == "arxiv")
        .expect("legacy settings should be backfilled with arxiv");
    assert!(arxiv.enabled);
    assert_eq!(arxiv.max_concurrency, 1);
    assert_eq!(arxiv.min_request_interval_ms, 3_000);
    assert_eq!(Path::new(&loaded.tasks_root), custom_tasks_root.as_path());
    assert!(custom_tasks_root.is_dir());
    assert!(custom_db_path.parent().expect("db parent").is_dir());
}

#[test]
fn m6_offline_demo_task_creates_basic_dual_write_artifacts() {
    let workspace = temp_dir("m6_offline_demo");
    let runtime = m6_runtime(&workspace);
    let payload: CreateTaskPayload =
        serde_json::from_str(include_str!("../../../examples/m6-demo-task-offline.json"))
            .expect("offline demo task should match the frozen create task DTO");

    let created = runtime
        .facade()
        .create_task(payload)
        .expect("draft task should create without network");
    let task_dir = workspace.join("tasks").join(&created.task_id);

    assert_eq!(created.status, "draft");
    assert!(task_dir.join("input").join("original_input.txt").exists());
    assert!(task_dir.join("task.json").exists());
    assert!(task_dir.join("summary.json").exists());
    assert!(task_dir.join("events.log").exists());
    assert!(task_dir.join("failures.csv").exists());
    assert!(task_dir
        .join("items")
        .join("001")
        .join("metadata.json")
        .exists());
    assert!(task_dir
        .join("items")
        .join("001")
        .join("source.json")
        .exists());

    let detail = runtime
        .facade()
        .get_task_detail(&created.task_id)
        .expect("created task detail should load");
    assert_eq!(detail.items.len(), 2);
}

#[test]
fn create_task_uses_globally_unique_item_ids_across_tasks() {
    let workspace = temp_dir("create_task_unique_item_ids");
    let runtime = m6_runtime(&workspace);
    let first = runtime
        .facade()
        .create_task(single_doi_payload("first"))
        .expect("first task should create");
    std::thread::sleep(Duration::from_millis(2));
    let second = runtime
        .facade()
        .create_task(single_doi_payload("second"))
        .expect("second task should not reuse the first item_id");

    let first_detail = runtime
        .facade()
        .get_task_detail(&first.task_id)
        .expect("first task detail should load");
    let second_detail = runtime
        .facade()
        .get_task_detail(&second.task_id)
        .expect("second task detail should load");

    assert_eq!(first_detail.items[0].seq_no, 1);
    assert_eq!(second_detail.items[0].seq_no, 1);
    assert_ne!(
        first_detail.items[0].item_id,
        second_detail.items[0].item_id
    );
    assert!(first_detail.items[0].item_id.starts_with(&first.task_id));
    assert!(second_detail.items[0].item_id.starts_with(&second.task_id));
}

#[test]
fn m6_online_demo_task_matches_create_task_dto() {
    let payload: CreateTaskPayload =
        serde_json::from_str(include_str!("../../../examples/m6-demo-task-online.json"))
            .expect("online demo task should match the frozen create task DTO");

    assert_eq!(payload.display_name, "m6-demo-online");
    assert_eq!(payload.raw_input_lines.len(), 1);
}

fn single_doi_payload(display_name: &str) -> CreateTaskPayload {
    CreateTaskPayload {
        display_name: display_name.to_string(),
        input_source_type: "multiline_text".to_string(),
        raw_input_lines: vec!["10.1371/journal.pone.0000308".to_string()],
        import_file_name: Some("batch.txt".to_string()),
        runtime_config_override: None,
    }
}

fn m6_runtime(workspace: &Path) -> AppRuntime {
    let repository = SqliteRepository::new(workspace.join("data").join("paperdesk.sqlite3"));
    build_runtime(workspace.to_path_buf(), repository)
}

fn build_runtime(workspace: std::path::PathBuf, repository: SqliteRepository) -> AppRuntime {
    AppRuntime::new(
        workspace,
        repository,
        Arc::new(M6NoopTaskExecutor),
        Arc::new(M6NoopLlmProvider),
        Arc::new(M6NoopEventSink::default()),
    )
    .expect("M6 runtime should initialize")
}

#[derive(Debug, Clone, Copy, Default)]
struct M6NoopEventSink;

impl EventSink for M6NoopEventSink {
    fn publish(&self, _event: &CoreEvent) -> Result<(), ContractError> {
        Ok(())
    }
}

fn provider_profile_with_marker() -> ProviderProfile {
    let mut profile = paperdesk_core::application::default_app_settings(Path::new("D:\\paperdesk"))
        .provider_profiles
        .into_iter()
        .next()
        .expect("default settings include a provider profile");
    profile.contact_email = Some("m6@example.com".to_string());
    profile
}
