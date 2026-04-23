use paperdesk_core::task_engine::{ExecuteTaskRequest, TaskControl, TaskEngine};
use paperdesk_core::{
    CreateTaskPayload, CreateTaskRuntimeConfigOverride, TaskRuntimeConfig, TaskStatus,
};
use test_fixtures::{FakeProviderSuite, DOI_NO_OA, DOI_SUCCESS};

fn runtime_config() -> TaskRuntimeConfig {
    TaskRuntimeConfig {
        metadata_concurrency: 4,
        download_concurrency: 2,
        metadata_timeout_secs: 15,
        download_timeout_secs: 90,
        retry_limit: 1,
    }
}

#[test]
fn happy_path_pipeline_runs_against_fake_providers() {
    let suite = FakeProviderSuite::default();
    let engine = TaskEngine::new(suite.metadata, suite.oa_locator, suite.pdf_downloader);

    let report = engine
        .execute(ExecuteTaskRequest {
            task_id: "task_m2_happy".to_string(),
            display_name: "happy".to_string(),
            tasks_root: r"D:\paperdesk\tasks".to_string(),
            created_at: "2026-04-22T00:00:00Z".to_string(),
            updated_at: "2026-04-22T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "happy".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec![DOI_SUCCESS.to_string()],
                import_file_name: Some("batch.txt".to_string()),
                runtime_config_override: Some(CreateTaskRuntimeConfigOverride {
                    metadata_concurrency: Some(4),
                    download_concurrency: Some(2),
                    metadata_timeout_secs: Some(15),
                    download_timeout_secs: Some(90),
                    retry_limit: Some(1),
                }),
            },
            runtime_config: runtime_config(),
            control: TaskControl {
                now_ms: 1_000,
                ..TaskControl::default()
            },
        })
        .expect("fake happy path should succeed");

    assert_eq!(report.task.status, TaskStatus::Completed);
    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].state, paperdesk_core::ItemState::Completed);
    assert_eq!(report.task.summary_snapshot.completed_items, 1);
    assert_eq!(report.audits.len(), 3);
}

#[test]
fn no_oa_fixture_schedules_retry_in_m2_skeleton() {
    let suite = FakeProviderSuite::default();
    let engine = TaskEngine::new(suite.metadata, suite.oa_locator, suite.pdf_downloader);

    let report = engine
        .execute(ExecuteTaskRequest {
            task_id: "task_m2_retry".to_string(),
            display_name: "retry".to_string(),
            tasks_root: r"D:\paperdesk\tasks".to_string(),
            created_at: "2026-04-22T00:00:00Z".to_string(),
            updated_at: "2026-04-22T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "retry".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec![DOI_NO_OA.to_string()],
                import_file_name: None,
                runtime_config_override: None,
            },
            runtime_config: runtime_config(),
            control: TaskControl {
                now_ms: 2_000,
                retry_delay_ms: 5_000,
                ..TaskControl::default()
            },
        })
        .expect("fake no-oa path should still produce a report");

    assert_eq!(report.task.status, TaskStatus::Queued);
    assert_eq!(
        report.items[0].state,
        paperdesk_core::ItemState::RetryScheduled
    );
    assert_eq!(
        report.items[0].failure_code,
        Some(paperdesk_core::FailureCode::OaNotFound)
    );
}
