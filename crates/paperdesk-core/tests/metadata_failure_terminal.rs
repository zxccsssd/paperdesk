mod common;

use common::temp_dir;
use paperdesk_core::task_engine::{ExecuteTaskRequest, TaskControl, TaskEngine};
use paperdesk_core::{
    ContractError, CreateTaskPayload, CreateTaskRuntimeConfigOverride, FailureCode, FailureStage,
    ItemState, MetadataQuery, MetadataResolutionOutcome, MetadataResolver, OALocateOutcome,
    OALocateQuery, OALocateService, PdfDownloadOutcome, PdfDownloadQuery, PdfDownloadService,
    ProviderAttemptAudit, ProviderFailure, ProviderKind, TaskRuntimeConfig,
};

const METADATA_NOT_FOUND_DOI: &str = "10.9999/paperdesk.metadata-not-found.v110";

#[derive(Clone, Copy)]
struct MetadataNotFoundResolver;

impl MetadataResolver for MetadataNotFoundResolver {
    fn resolve_metadata(
        &self,
        _query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        Err(ProviderFailure {
            error: ContractError::new(
                FailureCode::MetadataNotFound,
                FailureStage::MetadataResolution,
                format!(
                    "metadata not found from configured providers for `{METADATA_NOT_FOUND_DOI}`"
                ),
            ),
            audits: vec![
                audit(
                    "crossref",
                    Some(404),
                    "not_found",
                    Some(FailureCode::MetadataNotFound),
                ),
                audit(
                    "openalex",
                    Some(200),
                    "parse_error",
                    Some(FailureCode::MetadataNotFound),
                ),
            ],
            download_diagnostic: None,
        })
    }
}

#[derive(Clone, Copy)]
struct NeverOa;

impl OALocateService for NeverOa {
    fn locate_oa(&self, _query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        panic!("OA lookup should not run when metadata is terminally missing");
    }
}

#[derive(Clone, Copy)]
struct NeverDownload;

impl PdfDownloadService for NeverDownload {
    fn download_pdf(
        &self,
        _query: PdfDownloadQuery,
    ) -> Result<PdfDownloadOutcome, ProviderFailure> {
        panic!("PDF download should not run when metadata is terminally missing");
    }
}

#[test]
fn metadata_not_found_marks_item_failed_without_retry() {
    let engine = TaskEngine::new(MetadataNotFoundResolver, NeverOa, NeverDownload);
    let tasks_root = temp_dir("metadata_failure_terminal");

    let (report, artifacts) = engine
        .execute_with_artifacts(ExecuteTaskRequest {
            task_id: "task_metadata_not_found".to_string(),
            display_name: "metadata-not-found".to_string(),
            tasks_root: tasks_root.to_string_lossy().into_owned(),
            created_at: "2026-04-24T00:00:00Z".to_string(),
            updated_at: "2026-04-24T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "metadata-not-found".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec![METADATA_NOT_FOUND_DOI.to_string()],
                import_file_name: Some("demo.txt".to_string()),
                runtime_config_override: Some(CreateTaskRuntimeConfigOverride {
                    metadata_concurrency: Some(1),
                    download_concurrency: Some(1),
                    metadata_timeout_secs: Some(15),
                    download_timeout_secs: Some(90),
                    retry_limit: Some(1),
                }),
            },
            runtime_config: TaskRuntimeConfig {
                metadata_concurrency: 1,
                download_concurrency: 1,
                metadata_timeout_secs: 15,
                download_timeout_secs: 90,
                retry_limit: 1,
            },
            control: TaskControl::default(),
        })
        .expect("task execution should produce a terminal metadata failure");

    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].state, ItemState::Failed);
    assert_eq!(
        report.items[0].failure_code,
        Some(FailureCode::MetadataNotFound)
    );
    assert_eq!(
        report.items[0].failure_stage,
        Some(FailureStage::MetadataResolution)
    );
    assert_eq!(report.items[0].retry_count, 0);
    assert!(report.items[0].next_retry_at.is_none());
    assert_eq!(report.audits.len(), 2);
    assert!(artifacts.item_artifacts[0].metadata_json.is_none());
}

fn audit(
    provider_name: &str,
    http_status: Option<u16>,
    result_status: &str,
    error_code: Option<FailureCode>,
) -> ProviderAttemptAudit {
    ProviderAttemptAudit {
        attempt_id: format!("attempt-{provider_name}"),
        task_id: "task".to_string(),
        item_id: "item".to_string(),
        provider_name: provider_name.to_string(),
        provider_kind: ProviderKind::Metadata,
        stage: "resolve_metadata".to_string(),
        request_key: METADATA_NOT_FOUND_DOI.to_string(),
        http_status,
        result_status: result_status.to_string(),
        error_code,
        latency_ms: 1,
        attempt_no: 1,
        budget_cost: 1,
        started_at: "2026-04-24T00:00:00Z".to_string(),
        finished_at: "2026-04-24T00:00:00Z".to_string(),
    }
}
