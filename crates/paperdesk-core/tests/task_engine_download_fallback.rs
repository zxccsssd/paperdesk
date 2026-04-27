mod common;

use common::temp_dir;
use paperdesk_core::oa_locator_service::FixedOALocator;
use paperdesk_core::storage::repository::{MigrationRepository, SqliteRepository};
use paperdesk_core::storage::writer::FixedDualWriteCoordinator;
use paperdesk_core::task_engine::{
    build_task_write_bundle, ExecuteTaskRequest, TaskControl, TaskEngine, TaskExecutionArtifacts,
    TaskExecutionReport,
};
use paperdesk_core::{
    BackoffPolicy, CreateTaskPayload, FailureCode, ItemState, MetadataQuery,
    MetadataResolutionOutcome, MetadataResolver, OACandidate, OALocateOutcome, OALocateQuery,
    OALocateService, ProviderAttemptAudit, ProviderFailure, ProviderKind, ProviderProfile,
    ResolvedMetadata, RetryBackoffStrategy, RetryPolicy, TaskRuntimeConfig, TaskStatus,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::HttpPdfDownloader;
use std::fs;

#[derive(Clone, Copy)]
struct StubMetadata;

impl MetadataResolver for StubMetadata {
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        Ok(MetadataResolutionOutcome {
            metadata: ResolvedMetadata {
                doi: query.normalized_doi.clone(),
                title: "Download fallback fixture".to_string(),
                authors: vec!["Alice Smith".to_string()],
                first_author: Some("Alice Smith".to_string()),
                year: Some(2026),
                venue: Some("Fixture Journal".to_string()),
                publisher: Some("Fixture Publisher".to_string()),
                source_provider: "stub-metadata".to_string(),
                source_confidence: 100,
                completeness_score: 95,
                raw_payload_ref: None,
            },
            audits: vec![audit(
                "stub-metadata",
                ProviderKind::Metadata,
                &query.normalized_doi,
                Some(200),
                "ok",
                None,
            )],
        })
    }
}

#[derive(Clone)]
struct StubOa {
    candidates: Vec<OACandidate>,
}

impl OALocateService for StubOa {
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        Ok(OALocateOutcome {
            candidates: self.candidates.clone(),
            audits: vec![audit(
                "stub-oa",
                ProviderKind::OaLocator,
                &query.normalized_doi,
                Some(200),
                "ok",
                None,
            )],
        })
    }
}

#[test]
fn invalid_landing_candidate_falls_back_to_second_pdf_candidate() {
    let landing_url = "https://publisher.example.test/article";
    let pdf_url = "https://cdn.example.test/paper.pdf";
    let pdf_bytes = b"%PDF-1.7 selected second candidate";
    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            landing_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html>article landing page</html>".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            pdf_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/pdf".to_string())],
                body_bytes: pdf_bytes.to_vec(),
            }),
        );
    let (report, artifacts, tasks_root) = execute(
        vec![
            candidate(landing_url, "publisher.example.test", "unpaywall", 1),
            candidate(pdf_url, "cdn.example.test", "unpaywall", 2),
        ],
        transport,
        1,
        "task_invalid_then_pdf",
    );

    assert_eq!(report.task.status, TaskStatus::Completed);
    assert_eq!(report.items[0].state, ItemState::Completed);
    assert_eq!(
        download_audit_urls(&report.audits),
        vec![landing_url, pdf_url]
    );

    let source = artifacts.item_artifacts[0]
        .source_json
        .as_ref()
        .expect("source json should be recorded");
    assert_eq!(json_str(source, "selected_oa_url"), Some(pdf_url));
    let attempts = source
        .get("download_attempts")
        .and_then(|value| value.as_array())
        .expect("download attempts should be recorded");
    assert_eq!(attempts.len(), 2);
    assert_eq!(
        json_str(&attempts[0], "result_status"),
        Some("invalid_content")
    );
    assert_eq!(
        json_str(&attempts[0], "failure_code"),
        Some("pdf_invalid_content")
    );
    assert_eq!(json_str(&attempts[1], "result_status"), Some("ok"));

    let repository = SqliteRepository::new(tasks_root.join("paperdesk.db"));
    repository
        .migrate_to_latest()
        .expect("migrations should apply");
    let write_bundle =
        build_task_write_bundle(&report, &artifacts).expect("write bundle should build");
    FixedDualWriteCoordinator::new(repository)
        .persist(&tasks_root, &write_bundle)
        .expect("dual write should persist final PDF");
    let paper_pdf = tasks_root
        .join("task_invalid_then_pdf")
        .join("items")
        .join("001")
        .join("paper.pdf");
    assert_eq!(
        fs::read(paper_pdf).expect("paper.pdf should exist"),
        pdf_bytes
    );
}

#[test]
fn forbidden_candidate_falls_back_to_second_pdf_candidate() {
    let forbidden_url = "https://publisher.example.test/forbidden.pdf";
    let pdf_url = "https://cdn.example.test/paper.pdf";
    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            forbidden_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 403,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html><title>403</title></html>".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            pdf_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/pdf".to_string())],
                body_bytes: b"%PDF-1.7 selected after forbidden".to_vec(),
            }),
        );
    let (report, artifacts, _) = execute(
        vec![
            candidate(forbidden_url, "publisher.example.test", "unpaywall", 1),
            candidate(pdf_url, "cdn.example.test", "unpaywall", 2),
        ],
        transport,
        1,
        "task_forbidden_then_pdf",
    );

    assert_eq!(report.task.status, TaskStatus::Completed);
    assert_eq!(report.items[0].state, ItemState::Completed);
    assert_eq!(
        download_audit_urls(&report.audits),
        vec![forbidden_url, pdf_url]
    );

    let source = artifacts.item_artifacts[0]
        .source_json
        .as_ref()
        .expect("source json should be recorded");
    assert_eq!(json_str(source, "selected_oa_url"), Some(pdf_url));
    let attempts = source
        .get("download_attempts")
        .and_then(|value| value.as_array())
        .expect("download attempts should be recorded");
    assert_eq!(attempts.len(), 2);
    assert_eq!(json_str(&attempts[0], "result_status"), Some("forbidden"));
    assert_eq!(
        json_str(&attempts[0], "failure_code"),
        Some("pdf_forbidden")
    );
    assert_eq!(json_str(&attempts[1], "result_status"), Some("ok"));
}

#[test]
fn all_failed_candidates_keep_terminal_failure_and_record_attempts() {
    let landing_url = "https://publisher.example.test/article";
    let forbidden_url = "https://publisher.example.test/forbidden.pdf";
    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            landing_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html>article landing page</html>".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            forbidden_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 403,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html><title>403</title></html>".to_vec(),
            }),
        );
    let (report, artifacts, _) = execute(
        vec![
            candidate(landing_url, "publisher.example.test", "unpaywall", 1),
            candidate(forbidden_url, "publisher.example.test", "openalex", 2),
        ],
        transport,
        0,
        "task_all_candidates_fail",
    );

    assert_eq!(report.task.status, TaskStatus::CompletedWithFailures);
    assert_eq!(report.items[0].state, ItemState::PartialSuccess);
    assert_eq!(
        report.items[0].failure_code,
        Some(FailureCode::PdfForbidden)
    );
    assert_eq!(artifacts.item_artifacts[0].staged_pdf_path, None);

    let source = artifacts.item_artifacts[0]
        .source_json
        .as_ref()
        .expect("source json should be recorded");
    assert_eq!(json_str(source, "download_status"), Some("failed"));
    let attempts = source
        .get("download_attempts")
        .and_then(|value| value.as_array())
        .expect("download attempts should be recorded");
    assert_eq!(attempts.len(), 2);
    assert_eq!(
        json_str(&attempts[0], "failure_code"),
        Some("pdf_invalid_content")
    );
    assert_eq!(
        json_str(&attempts[1], "failure_code"),
        Some("pdf_forbidden")
    );
    assert_eq!(
        download_audit_urls(&report.audits),
        vec![landing_url, forbidden_url]
    );
}

#[test]
fn all_failed_candidates_summarize_site_challenge_before_later_errors() {
    let challenge_url = "https://academic.oup.com/paper.pdf";
    let repository_url = "https://repository.example.test/handle/123";
    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            challenge_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 403,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html><title>security verification</title></html>".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            repository_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 500,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html>temporary repository error</html>".to_vec(),
            }),
        );
    let (report, artifacts, _) = execute(
        vec![
            candidate(challenge_url, "academic.oup.com", "unpaywall", 1),
            candidate(repository_url, "repository.example.test", "unpaywall", 2),
        ],
        transport,
        0,
        "task_site_challenge_then_repository_error",
    );

    assert_eq!(report.task.status, TaskStatus::CompletedWithFailures);
    assert_eq!(report.items[0].state, ItemState::PartialSuccess);
    assert_eq!(
        report.items[0].failure_code,
        Some(FailureCode::PdfForbidden)
    );

    let source = artifacts.item_artifacts[0]
        .source_json
        .as_ref()
        .expect("source json should be recorded");
    assert_eq!(json_str(source, "selected_oa_url"), Some(challenge_url));
    let download = source
        .get("download")
        .expect("download diagnostic should be recorded");
    assert_eq!(
        json_str(download, "body_prefix_kind"),
        Some("site_challenge")
    );
    let attempts = source
        .get("download_attempts")
        .and_then(|value| value.as_array())
        .expect("download attempts should be recorded");
    assert_eq!(attempts.len(), 2);
    assert_eq!(
        json_str(&attempts[0], "body_prefix_kind"),
        Some("site_challenge")
    );
    assert_eq!(
        json_str(&attempts[1], "failure_code"),
        Some("download_interrupted")
    );
}

#[test]
fn normalized_candidate_success_updates_selected_oa_url() {
    let doi_url = "https://doi.org/10.1371/journal.pone.0309052";
    let normalized_pdf_url =
        "https://journals.plos.org/plosone/article/file?id=10.1371/journal.pone.0309052&type=printable";
    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            normalized_pdf_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/pdf".to_string())],
                body_bytes: b"%PDF-1.7 normalized plos candidate".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            doi_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html>PLOS article landing</html>".to_vec(),
            }),
        );
    let (report, artifacts, _) = execute_with_normalizer_for_doi(
        vec![candidate(doi_url, "doi.org", "openalex", 1)],
        transport,
        1,
        "task_normalized_candidate_success",
        "10.1371/journal.pone.0309052",
    );

    assert_eq!(report.task.status, TaskStatus::Completed);
    assert_eq!(report.items[0].state, ItemState::Completed);
    let source = artifacts.item_artifacts[0]
        .source_json
        .as_ref()
        .expect("source json should be recorded");
    assert_eq!(
        json_str(source, "selected_oa_url"),
        Some(normalized_pdf_url)
    );
    let candidates = source
        .get("oa_candidates")
        .and_then(|value| value.as_array())
        .expect("oa candidates should be recorded");
    assert_eq!(
        json_str(&candidates[0], "candidate_origin"),
        Some("normalized_from_plos_doi")
    );
    let attempts = source
        .get("download_attempts")
        .and_then(|value| value.as_array())
        .expect("download attempts should be recorded");
    assert_eq!(attempts.len(), 1);
    assert_eq!(json_str(&attempts[0], "url"), Some(normalized_pdf_url));
    assert_eq!(
        json_str(&attempts[0], "candidate_origin"),
        Some("normalized_from_plos_doi")
    );
}

#[test]
fn normalized_pdf_failure_keeps_complete_download_attempts() {
    let landing_url = "https://www.mdpi.com/2077-0472/15/3/332/";
    let normalized_pdf_url = "https://www.mdpi.com/2077-0472/15/3/332/pdf";
    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            normalized_pdf_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 403,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html><title>403</title></html>".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            landing_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 403,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html><title>403</title></html>".to_vec(),
            }),
        );
    let (report, artifacts, _) = execute_with_normalizer(
        vec![candidate(landing_url, "www.mdpi.com", "openalex", 1)],
        transport,
        0,
        "task_normalized_candidate_forbidden",
    );

    assert_eq!(report.task.status, TaskStatus::CompletedWithFailures);
    assert_eq!(report.items[0].state, ItemState::PartialSuccess);
    assert_eq!(
        report.items[0].failure_code,
        Some(FailureCode::PdfForbidden)
    );
    let source = artifacts.item_artifacts[0]
        .source_json
        .as_ref()
        .expect("source json should be recorded");
    let attempts = source
        .get("download_attempts")
        .and_then(|value| value.as_array())
        .expect("download attempts should be recorded");
    assert_eq!(attempts.len(), 2);
    assert_eq!(json_str(&attempts[0], "url"), Some(normalized_pdf_url));
    assert_eq!(
        json_str(&attempts[0], "candidate_origin"),
        Some("normalized_from_landing_page")
    );
    assert_eq!(
        json_str(&attempts[0], "failure_code"),
        Some("pdf_forbidden")
    );
    assert_eq!(json_str(&attempts[1], "url"), Some(landing_url));
}

#[test]
fn oxford_forbidden_is_not_normalized_into_fake_success() {
    let doi_url = "https://doi.org/10.1093/jxb/erp345";
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        doi_url,
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 403,
            headers: vec![("content-type".to_string(), "text/html".to_string())],
            body_bytes: b"<html><title>403</title></html>".to_vec(),
        }),
    );
    let (report, artifacts, _) = execute_with_normalizer(
        vec![candidate(doi_url, "doi.org", "openalex", 1)],
        transport,
        0,
        "task_oxford_forbidden",
    );

    assert_eq!(report.task.status, TaskStatus::CompletedWithFailures);
    assert_eq!(report.items[0].state, ItemState::PartialSuccess);
    assert_eq!(
        report.items[0].failure_code,
        Some(FailureCode::PdfForbidden)
    );
    let source = artifacts.item_artifacts[0]
        .source_json
        .as_ref()
        .expect("source json should be recorded");
    let candidates = source
        .get("oa_candidates")
        .and_then(|value| value.as_array())
        .expect("oa candidates should be recorded");
    assert_eq!(candidates.len(), 1);
    assert!(candidates[0].get("candidate_origin").is_none());
    let attempts = source
        .get("download_attempts")
        .and_then(|value| value.as_array())
        .expect("download attempts should be recorded");
    assert_eq!(attempts.len(), 1);
    assert_eq!(json_str(&attempts[0], "url"), Some(doi_url));
}

fn execute(
    candidates: Vec<OACandidate>,
    transport: MockHttpTransport,
    retry_limit: u8,
    task_id: &str,
) -> (
    TaskExecutionReport,
    TaskExecutionArtifacts,
    std::path::PathBuf,
) {
    execute_for_doi(
        candidates,
        transport,
        retry_limit,
        task_id,
        "10.1000/download-fallback",
    )
}

fn execute_for_doi(
    candidates: Vec<OACandidate>,
    transport: MockHttpTransport,
    retry_limit: u8,
    task_id: &str,
    doi: &str,
) -> (
    TaskExecutionReport,
    TaskExecutionArtifacts,
    std::path::PathBuf,
) {
    let engine = TaskEngine::new(
        StubMetadata,
        StubOa { candidates },
        HttpPdfDownloader::new(transport, profile()),
    );
    let workspace = temp_dir(task_id);
    let tasks_root = workspace.join("tasks");
    let (report, artifacts) = engine
        .execute_with_artifacts(ExecuteTaskRequest {
            task_id: task_id.to_string(),
            display_name: "download fallback".to_string(),
            tasks_root: tasks_root.to_string_lossy().into_owned(),
            created_at: "2026-04-27T00:00:00Z".to_string(),
            updated_at: "2026-04-27T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "download fallback".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec![doi.to_string()],
                import_file_name: None,
                runtime_config_override: None,
            },
            runtime_config: runtime_config(retry_limit),
            control: TaskControl::default(),
        })
        .expect("task should execute");

    (report, artifacts, tasks_root)
}

fn execute_with_normalizer(
    candidates: Vec<OACandidate>,
    transport: MockHttpTransport,
    retry_limit: u8,
    task_id: &str,
) -> (
    TaskExecutionReport,
    TaskExecutionArtifacts,
    std::path::PathBuf,
) {
    execute_with_normalizer_for_doi(
        candidates,
        transport,
        retry_limit,
        task_id,
        "10.1000/download-fallback",
    )
}

fn execute_with_normalizer_for_doi(
    candidates: Vec<OACandidate>,
    transport: MockHttpTransport,
    retry_limit: u8,
    task_id: &str,
    doi: &str,
) -> (
    TaskExecutionReport,
    TaskExecutionArtifacts,
    std::path::PathBuf,
) {
    let engine = TaskEngine::new(
        StubMetadata,
        FixedOALocator::new(
            StubOa { candidates },
            StubOa {
                candidates: Vec::new(),
            },
        ),
        HttpPdfDownloader::new(transport, profile()),
    );
    let workspace = temp_dir(task_id);
    let tasks_root = workspace.join("tasks");
    let (report, artifacts) = engine
        .execute_with_artifacts(ExecuteTaskRequest {
            task_id: task_id.to_string(),
            display_name: "download fallback".to_string(),
            tasks_root: tasks_root.to_string_lossy().into_owned(),
            created_at: "2026-04-27T00:00:00Z".to_string(),
            updated_at: "2026-04-27T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "download fallback".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec![doi.to_string()],
                import_file_name: None,
                runtime_config_override: None,
            },
            runtime_config: runtime_config(retry_limit),
            control: TaskControl::default(),
        })
        .expect("task should execute");

    (report, artifacts, tasks_root)
}

fn runtime_config(retry_limit: u8) -> TaskRuntimeConfig {
    TaskRuntimeConfig {
        metadata_concurrency: 1,
        download_concurrency: 1,
        metadata_timeout_secs: 15,
        download_timeout_secs: 90,
        retry_limit,
    }
}

fn profile() -> ProviderProfile {
    ProviderProfile {
        provider_name: "downloader".to_string(),
        enabled: true,
        contact_email: Some("download@example.com".to_string()),
        api_key: None,
        base_url: "https://download.example.test".to_string(),
        max_concurrency: 1,
        min_request_interval_ms: 0,
        retry_policy: RetryPolicy {
            max_attempts: 1,
            retryable_status_codes: vec![500, 503],
            retryable_error_kinds: vec!["download_interrupted".to_string()],
        },
        backoff_policy: BackoffPolicy {
            strategy: RetryBackoffStrategy::ExponentialJitter,
            base_delay_ms: 1,
            max_delay_ms: 2,
        },
        daily_budget: Some(10),
        user_agent_suffix: Some("paperdesk-tests".to_string()),
    }
}

fn candidate(url: &str, host: &str, source_provider: &str, priority: u8) -> OACandidate {
    OACandidate {
        url: url.to_string(),
        host: host.to_string(),
        license: Some("cc-by".to_string()),
        version: Some("published".to_string()),
        source_provider: source_provider.to_string(),
        access_check_status: "ok".to_string(),
        priority,
        candidate_origin: None,
        original_url: None,
    }
}

fn audit(
    provider_name: &str,
    provider_kind: ProviderKind,
    request_key: &str,
    http_status: Option<u16>,
    result_status: &str,
    error_code: Option<FailureCode>,
) -> ProviderAttemptAudit {
    ProviderAttemptAudit {
        attempt_id: format!("{provider_name}:{request_key}"),
        task_id: "unknown-task".to_string(),
        item_id: "unknown-item".to_string(),
        provider_name: provider_name.to_string(),
        provider_kind,
        stage: "unknown".to_string(),
        request_key: request_key.to_string(),
        http_status,
        result_status: result_status.to_string(),
        error_code,
        latency_ms: 1,
        attempt_no: 1,
        budget_cost: 1,
        started_at: "2026-04-27T00:00:00Z".to_string(),
        finished_at: "2026-04-27T00:00:01Z".to_string(),
    }
}

fn download_audit_urls(audits: &[ProviderAttemptAudit]) -> Vec<&str> {
    audits
        .iter()
        .filter(|audit| audit.provider_kind == ProviderKind::PdfDownloader)
        .map(|audit| audit.request_key.as_str())
        .collect()
}

fn json_str<'a>(value: &'a serde_json::Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(|value| value.as_str())
}
