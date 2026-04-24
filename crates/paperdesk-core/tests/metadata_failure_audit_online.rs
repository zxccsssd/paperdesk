mod common;

use common::temp_dir;
use paperdesk_core::metadata_service::FixedMetadataOrchestrator;
use paperdesk_core::task_engine::{ExecuteTaskRequest, TaskControl, TaskEngine};
use paperdesk_core::{
    BackoffPolicy, CreateTaskPayload, CreateTaskRuntimeConfigOverride, FailureCode, FailureStage,
    ItemState, OALocateOutcome, OALocateQuery, OALocateService, PdfDownloadOutcome,
    PdfDownloadQuery, PdfDownloadService, ProviderFailure, ProviderProfile, RetryBackoffStrategy,
    RetryPolicy, TaskRuntimeConfig,
};
use provider_http::{CrossrefMetadataProvider, OpenAlexMetadataProvider, ShellHttpTransport};

#[derive(Clone, Copy)]
struct NeverOa;

impl OALocateService for NeverOa {
    fn locate_oa(&self, _query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        panic!("OA lookup should not run when metadata resolution is terminally missing");
    }
}

#[derive(Clone, Copy)]
struct NeverDownload;

impl PdfDownloadService for NeverDownload {
    fn download_pdf(
        &self,
        _query: PdfDownloadQuery,
    ) -> Result<PdfDownloadOutcome, ProviderFailure> {
        panic!("PDF download should not run when metadata resolution is terminally missing");
    }
}

#[test]
#[ignore = "requires public provider APIs"]
fn synthetic_metadata_not_found_doi_stays_failed_and_openalex_attempt_is_not_found() {
    let doi = "10.9999/paperdesk.metadata-not-found.v110";
    let contact_email = std::env::var("PAPERDESK_CONTACT_EMAIL")
        .unwrap_or_else(|_| "researcher@example.com".to_string());

    let metadata = FixedMetadataOrchestrator::new(
        CrossrefMetadataProvider::new(
            ShellHttpTransport,
            profile("crossref", "https://api.crossref.org", Some(&contact_email)),
        ),
        OpenAlexMetadataProvider::new(
            ShellHttpTransport,
            profile("openalex", "https://api.openalex.org", Some(&contact_email)),
        ),
    );
    let engine = TaskEngine::new(metadata, NeverOa, NeverDownload);
    let tasks_root = temp_dir("metadata_failure_audit_online");

    let (report, _artifacts) = engine
        .execute_with_artifacts(ExecuteTaskRequest {
            task_id: "task_metadata_failure_online".to_string(),
            display_name: "metadata-failure-online".to_string(),
            tasks_root: tasks_root.to_string_lossy().into_owned(),
            created_at: "2026-04-24T00:00:00Z".to_string(),
            updated_at: "2026-04-24T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "metadata-failure-online".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec![doi.to_string()],
                import_file_name: Some("metadata-failure-online.txt".to_string()),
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
        .expect("real metadata provider chain should produce a terminal metadata failure");

    assert_eq!(report.items.len(), 1);
    assert_eq!(report.items[0].state, ItemState::Failed);
    assert_eq!(
        report.items[0].failure_stage,
        Some(FailureStage::MetadataResolution)
    );
    assert_eq!(
        report.items[0].failure_code,
        Some(FailureCode::MetadataNotFound)
    );
    assert!(!report.items[0].retryable);
    assert_eq!(report.items[0].retry_count, 0);
    assert_eq!(report.audits.len(), 2);

    let openalex_attempt = report
        .audits
        .iter()
        .find(|attempt| attempt.provider_name == "openalex")
        .expect("OpenAlex attempt should be retained");
    assert_eq!(openalex_attempt.result_status, "not_found");
    assert_eq!(
        openalex_attempt.error_code,
        Some(FailureCode::MetadataNotFound)
    );
}

fn profile(name: &str, base_url: &str, email: Option<&str>) -> ProviderProfile {
    ProviderProfile {
        provider_name: name.to_string(),
        enabled: true,
        contact_email: email.map(str::to_string),
        api_key: None,
        base_url: base_url.to_string(),
        max_concurrency: 1,
        min_request_interval_ms: 0,
        retry_policy: RetryPolicy {
            max_attempts: 1,
            retryable_status_codes: vec![429, 500, 503],
            retryable_error_kinds: vec!["internal_error".to_string()],
        },
        backoff_policy: BackoffPolicy {
            strategy: RetryBackoffStrategy::ExponentialJitter,
            base_delay_ms: 1,
            max_delay_ms: 2,
        },
        daily_budget: Some(10),
        user_agent_suffix: Some("paperdesk-metadata-audit".to_string()),
    }
}
