mod common;

use common::temp_dir;
use paperdesk_core::metadata_service::{
    should_fallback_after_primary_not_found_or_retryable_supplement_error,
    ConditionalMetadataFallback, FixedMetadataOrchestrator,
};
use paperdesk_core::oa_locator_service::{ConditionalPrimaryOALocator, FixedOALocator};
use paperdesk_core::pdf_download_service::ManagedPdfDownloadService;
use paperdesk_core::storage::repository::{
    MigrationRepository, SqliteRepository, TaskBundleRepository, MIRROR_STATE_READY,
};
use paperdesk_core::storage::writer::FixedDualWriteCoordinator;
use paperdesk_core::task_engine::{
    build_task_write_bundle, ExecuteTaskRequest, TaskControl, TaskEngine,
};
use paperdesk_core::{
    BackoffPolicy, CreateTaskPayload, CreateTaskRuntimeConfigOverride, ItemState, ProviderProfile,
    RetryBackoffStrategy, RetryPolicy, TaskRuntimeConfig, TaskStatus,
};
use provider_http::common::{is_supported_arxiv_doi, percent_encode_component};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::{
    ArxivMetadataProvider, ArxivOALocator, CrossrefMetadataProvider, HttpPdfDownloader,
    OpenAlexMetadataProvider, OpenAlexOALocator, UnpaywallOALocator,
};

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
        user_agent_suffix: Some("paperdesk-tests".to_string()),
    }
}

fn runtime_config() -> TaskRuntimeConfig {
    TaskRuntimeConfig {
        metadata_concurrency: 2,
        download_concurrency: 1,
        metadata_timeout_secs: 15,
        download_timeout_secs: 90,
        retry_limit: 1,
    }
}

#[test]
fn real_provider_chain_feeds_dual_write_protocol() {
    let doi = "10.1000/demo";
    let crossref_url = format!(
        "https://api.crossref.org/works/{}",
        percent_encode_component(doi)
    );
    let openalex_filter = percent_encode_component(&format!("doi:https://doi.org/{doi}"));
    let openalex_url = format!(
        "https://api.openalex.org/works?filter={openalex_filter}&per-page=1&mailto={}",
        percent_encode_component("researcher@example.com")
    );
    let unpaywall_url = format!(
        "https://api.unpaywall.org/{}?email={}",
        percent_encode_component(doi),
        percent_encode_component("researcher@example.com")
    );
    let pdf_url = "https://oa.example.test/paper.pdf";

    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            &crossref_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{
                  "message": {
                    "DOI": "10.1000/demo",
                    "title": ["Crossref Title"],
                    "author": [{"given":"Alice","family":"Smith"}],
                    "publisher": "",
                    "container-title": [""],
                    "issued": {"date-parts": [[2024]]}
                  }
                }"#
                .to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            &openalex_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{
                  "results": [{
                    "doi": "https://doi.org/10.1000/demo",
                    "display_name": "OpenAlex Title",
                    "publication_year": 2024,
                    "authorships": [{"author": {"display_name": "Alice Smith"}}],
                    "primary_location": {
                      "source": {
                        "display_name": "OpenAlex Venue",
                        "host_organization_name": "OpenAlex Publisher"
                      }
                    }
                  }]
                }"#
                .to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            &unpaywall_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: format!(
                    r#"{{
                      "best_oa_location": {{
                        "url_for_pdf": "{pdf_url}",
                        "license": "cc-by",
                        "version": "published"
                      }},
                      "oa_locations": []
                    }}"#
                )
                .into_bytes(),
            }),
        )
        .with_fixture(
            "GET",
            pdf_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/pdf".to_string())],
                body_bytes: b"%PDF-1.7 integrated chain".to_vec(),
            }),
        );

    let metadata_primary = FixedMetadataOrchestrator::new(
        CrossrefMetadataProvider::new(
            transport.clone(),
            profile(
                "crossref",
                "https://api.crossref.org",
                Some("researcher@example.com"),
            ),
        ),
        OpenAlexMetadataProvider::new(
            transport.clone(),
            profile(
                "openalex",
                "https://api.openalex.org",
                Some("researcher@example.com"),
            ),
        ),
    );
    let metadata = ConditionalMetadataFallback::new(
        metadata_primary,
        ArxivMetadataProvider::new(
            transport.clone(),
            profile(
                "arxiv",
                "https://export.arxiv.org/api",
                Some("researcher@example.com"),
            ),
        ),
        should_use_arxiv_metadata_fallback,
    );
    let oa_fallback = FixedOALocator::new(
        UnpaywallOALocator::new(
            transport.clone(),
            profile(
                "unpaywall",
                "https://api.unpaywall.org",
                Some("researcher@example.com"),
            ),
        ),
        OpenAlexOALocator::new(
            transport.clone(),
            profile(
                "openalex",
                "https://api.openalex.org",
                Some("researcher@example.com"),
            ),
        ),
    );
    let oa = ConditionalPrimaryOALocator::new(
        ArxivOALocator::new(profile(
            "arxiv",
            "https://export.arxiv.org/api",
            Some("researcher@example.com"),
        )),
        oa_fallback,
        |query: &paperdesk_core::OALocateQuery| is_supported_arxiv_doi(&query.normalized_doi),
    );
    let downloader = ManagedPdfDownloadService::new(HttpPdfDownloader::new(
        transport,
        profile(
            "downloader",
            "https://download.example.test",
            Some("researcher@example.com"),
        ),
    ));
    let engine = TaskEngine::new(metadata, oa, downloader);

    let workspace = temp_dir("task_engine_real_chain");
    let tasks_root = workspace.join("tasks");
    let db_path = workspace.join("paperdesk.db");
    let repository = SqliteRepository::new(&db_path);
    repository
        .migrate_to_latest()
        .expect("migrations should apply");

    let (report, artifacts) = engine
        .execute_with_artifacts(ExecuteTaskRequest {
            task_id: "task_real_chain".to_string(),
            display_name: "real".to_string(),
            tasks_root: tasks_root.to_string_lossy().into_owned(),
            created_at: "2026-04-22T00:00:00Z".to_string(),
            updated_at: "2026-04-22T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "real".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec![doi.to_string()],
                import_file_name: Some("demo.txt".to_string()),
                runtime_config_override: Some(CreateTaskRuntimeConfigOverride {
                    metadata_concurrency: Some(2),
                    download_concurrency: Some(1),
                    metadata_timeout_secs: Some(15),
                    download_timeout_secs: Some(90),
                    retry_limit: Some(1),
                }),
            },
            runtime_config: runtime_config(),
            control: TaskControl::default(),
        })
        .expect("real chain should complete");

    assert_eq!(report.task.status, TaskStatus::Completed);
    assert_eq!(report.items[0].state, ItemState::Completed);
    assert_eq!(report.audits.len(), 4);
    assert!(report
        .audits
        .iter()
        .all(|audit| audit.provider_name != "arxiv"));
    assert_eq!(artifacts.item_artifacts.len(), 1);
    assert!(artifacts.item_artifacts[0].staged_pdf_path.is_some());

    let write_bundle =
        build_task_write_bundle(&report, &artifacts).expect("write bundle should build");
    FixedDualWriteCoordinator::new(repository.clone())
        .persist(&tasks_root, &write_bundle)
        .expect("dual write should commit staged outputs");

    let task_dir = tasks_root.join("task_real_chain");
    assert!(task_dir.join("task.json").exists());
    assert!(task_dir.join("summary.json").exists());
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
    assert!(task_dir
        .join("items")
        .join("001")
        .join("paper.pdf")
        .exists());
    assert!(!task_dir
        .join("items")
        .join("001")
        .join("paper.pdf.part")
        .exists());

    let loaded = repository
        .load_task_bundle("task_real_chain")
        .expect("bundle load should succeed")
        .expect("bundle should exist");
    assert_eq!(loaded.mirror_state, MIRROR_STATE_READY);
    assert_eq!(loaded.items[0].state, ItemState::Completed);
}

#[test]
fn arxiv_provider_chain_completes_and_records_arxiv_provenance() {
    let doi = "10.48550/arxiv.1909.12754";
    let crossref_url = format!(
        "https://api.crossref.org/works/{}",
        percent_encode_component(doi)
    );
    let openalex_filter = percent_encode_component(&format!("doi:https://doi.org/{doi}"));
    let openalex_url = format!(
        "https://api.openalex.org/works?filter={openalex_filter}&per-page=1&mailto={}",
        percent_encode_component("researcher@example.com")
    );
    let arxiv_url = "https://export.arxiv.org/api/query?id_list=1909.12754";
    let arxiv_pdf_url = "https://arxiv.org/pdf/1909.12754";

    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            &crossref_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 404,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{"status":"resource not found"}"#.to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            &openalex_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{"results":[]}"#.to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            arxiv_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![(
                    "content-type".to_string(),
                    "application/atom+xml".to_string(),
                )],
                body_bytes: br#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <entry>
    <published>2019-09-27T17:54:21Z</published>
    <title>Attention Is All You Need to Read</title>
    <author><name>Alice Smith</name></author>
    <author><name>Bob Zhang</name></author>
  </entry>
</feed>"#
                    .to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            arxiv_pdf_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/pdf".to_string())],
                body_bytes: b"%PDF-1.7 arxiv integrated chain".to_vec(),
            }),
        );

    let metadata_primary = FixedMetadataOrchestrator::new(
        CrossrefMetadataProvider::new(
            transport.clone(),
            profile(
                "crossref",
                "https://api.crossref.org",
                Some("researcher@example.com"),
            ),
        ),
        OpenAlexMetadataProvider::new(
            transport.clone(),
            profile(
                "openalex",
                "https://api.openalex.org",
                Some("researcher@example.com"),
            ),
        ),
    );
    let metadata = ConditionalMetadataFallback::new(
        metadata_primary,
        ArxivMetadataProvider::new(
            transport.clone(),
            profile(
                "arxiv",
                "https://export.arxiv.org/api",
                Some("researcher@example.com"),
            ),
        ),
        should_use_arxiv_metadata_fallback,
    );
    let oa_fallback = FixedOALocator::new(
        UnpaywallOALocator::new(
            transport.clone(),
            profile(
                "unpaywall",
                "https://api.unpaywall.org",
                Some("researcher@example.com"),
            ),
        ),
        OpenAlexOALocator::new(
            transport.clone(),
            profile(
                "openalex",
                "https://api.openalex.org",
                Some("researcher@example.com"),
            ),
        ),
    );
    let oa = ConditionalPrimaryOALocator::new(
        ArxivOALocator::new(profile(
            "arxiv",
            "https://export.arxiv.org/api",
            Some("researcher@example.com"),
        )),
        oa_fallback,
        |query: &paperdesk_core::OALocateQuery| is_supported_arxiv_doi(&query.normalized_doi),
    );
    let downloader = ManagedPdfDownloadService::new(HttpPdfDownloader::new(
        transport,
        profile(
            "downloader",
            "https://download.example.test",
            Some("researcher@example.com"),
        ),
    ));
    let engine = TaskEngine::new(metadata, oa, downloader);

    let workspace = temp_dir("task_engine_arxiv_real_chain");
    let tasks_root = workspace.join("tasks");
    let db_path = workspace.join("paperdesk.db");
    let repository = SqliteRepository::new(&db_path);
    repository
        .migrate_to_latest()
        .expect("migrations should apply");

    let (report, artifacts) = engine
        .execute_with_artifacts(ExecuteTaskRequest {
            task_id: "task_arxiv_chain".to_string(),
            display_name: "arxiv".to_string(),
            tasks_root: tasks_root.to_string_lossy().into_owned(),
            created_at: "2026-04-24T00:00:00Z".to_string(),
            updated_at: "2026-04-24T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "arxiv".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec!["10.48550/arXiv.1909.12754".to_string()],
                import_file_name: Some("arxiv.txt".to_string()),
                runtime_config_override: Some(CreateTaskRuntimeConfigOverride {
                    metadata_concurrency: Some(2),
                    download_concurrency: Some(1),
                    metadata_timeout_secs: Some(15),
                    download_timeout_secs: Some(90),
                    retry_limit: Some(1),
                }),
            },
            runtime_config: runtime_config(),
            control: TaskControl::default(),
        })
        .expect("arxiv chain should complete");

    assert_eq!(report.task.status, TaskStatus::Completed);
    assert_eq!(report.items[0].state, ItemState::Completed);
    assert_eq!(report.items[0].normalized_doi, doi);
    assert_eq!(report.audits.len(), 5);
    assert_eq!(
        report
            .audits
            .iter()
            .map(|audit| (audit.provider_name.as_str(), audit.result_status.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("crossref", "not_found"),
            ("openalex", "not_found"),
            ("arxiv", "ok"),
            ("arxiv", "ok"),
            ("downloader", "ok"),
        ]
    );
    assert_eq!(artifacts.item_artifacts.len(), 1);
    let artifact = &artifacts.item_artifacts[0];
    assert!(artifact.staged_pdf_path.is_some());
    assert_eq!(
        artifact
            .metadata_json
            .as_ref()
            .and_then(|json| json.get("source_provider"))
            .and_then(|value| value.as_str()),
        Some("arxiv")
    );
    assert_eq!(
        artifact
            .source_json
            .as_ref()
            .and_then(|json| json.get("metadata_source"))
            .and_then(|value| value.get("provider"))
            .and_then(|value| value.as_str()),
        Some("arxiv")
    );
    assert_eq!(
        artifact
            .source_json
            .as_ref()
            .and_then(|json| json.get("metadata_source"))
            .and_then(|value| value.get("arxiv_id"))
            .and_then(|value| value.as_str()),
        Some("1909.12754")
    );
    assert_eq!(
        artifact
            .source_json
            .as_ref()
            .and_then(|json| json.get("oa_candidates"))
            .and_then(|value| value.as_array())
            .and_then(|value| value.first())
            .and_then(|value| value.get("source_provider"))
            .and_then(|value| value.as_str()),
        Some("arxiv")
    );
    assert_eq!(
        artifact
            .source_json
            .as_ref()
            .and_then(|json| json.get("selected_oa_url"))
            .and_then(|value| value.as_str()),
        Some(arxiv_pdf_url)
    );

    let write_bundle =
        build_task_write_bundle(&report, &artifacts).expect("write bundle should build");
    FixedDualWriteCoordinator::new(repository.clone())
        .persist(&tasks_root, &write_bundle)
        .expect("dual write should commit staged outputs");

    let task_dir = tasks_root.join("task_arxiv_chain");
    assert!(task_dir
        .join("items")
        .join("001")
        .join("paper.pdf")
        .exists());

    let loaded = repository
        .load_task_bundle("task_arxiv_chain")
        .expect("bundle load should succeed")
        .expect("bundle should exist");
    assert_eq!(loaded.mirror_state, MIRROR_STATE_READY);
    assert_eq!(loaded.items[0].state, ItemState::Completed);
}

#[test]
fn arxiv_provider_chain_completes_after_retryable_openalex_metadata_error() {
    let doi = "10.48550/arxiv.1909.12754";
    let crossref_url = format!(
        "https://api.crossref.org/works/{}",
        percent_encode_component(doi)
    );
    let openalex_filter = percent_encode_component(&format!("doi:https://doi.org/{doi}"));
    let openalex_url = format!(
        "https://api.openalex.org/works?filter={openalex_filter}&per-page=1&mailto={}",
        percent_encode_component("researcher@example.com")
    );
    let arxiv_url = "https://export.arxiv.org/api/query?id_list=1909.12754";
    let arxiv_pdf_url = "https://arxiv.org/pdf/1909.12754";

    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            &crossref_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 404,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{"status":"resource not found"}"#.to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            &openalex_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 429,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{"error":"rate limited"}"#.to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            arxiv_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![(
                    "content-type".to_string(),
                    "application/atom+xml".to_string(),
                )],
                body_bytes: br#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <entry>
    <published>2019-09-27T17:54:21Z</published>
    <title>Attention Is All You Need to Read</title>
    <author><name>Alice Smith</name></author>
    <author><name>Bob Zhang</name></author>
  </entry>
</feed>"#
                    .to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            arxiv_pdf_url,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/pdf".to_string())],
                body_bytes: b"%PDF-1.7 arxiv retryable openalex chain".to_vec(),
            }),
        );

    let metadata_primary = FixedMetadataOrchestrator::new(
        CrossrefMetadataProvider::new(
            transport.clone(),
            profile(
                "crossref",
                "https://api.crossref.org",
                Some("researcher@example.com"),
            ),
        ),
        OpenAlexMetadataProvider::new(
            transport.clone(),
            profile(
                "openalex",
                "https://api.openalex.org",
                Some("researcher@example.com"),
            ),
        ),
    );
    let metadata = ConditionalMetadataFallback::new(
        metadata_primary,
        ArxivMetadataProvider::new(
            transport.clone(),
            profile(
                "arxiv",
                "https://export.arxiv.org/api",
                Some("researcher@example.com"),
            ),
        ),
        should_use_arxiv_metadata_fallback,
    );
    let oa_fallback = FixedOALocator::new(
        UnpaywallOALocator::new(
            transport.clone(),
            profile(
                "unpaywall",
                "https://api.unpaywall.org",
                Some("researcher@example.com"),
            ),
        ),
        OpenAlexOALocator::new(
            transport.clone(),
            profile(
                "openalex",
                "https://api.openalex.org",
                Some("researcher@example.com"),
            ),
        ),
    );
    let oa = ConditionalPrimaryOALocator::new(
        ArxivOALocator::new(profile(
            "arxiv",
            "https://export.arxiv.org/api",
            Some("researcher@example.com"),
        )),
        oa_fallback,
        |query: &paperdesk_core::OALocateQuery| is_supported_arxiv_doi(&query.normalized_doi),
    );
    let downloader = ManagedPdfDownloadService::new(HttpPdfDownloader::new(
        transport,
        profile(
            "downloader",
            "https://download.example.test",
            Some("researcher@example.com"),
        ),
    ));
    let engine = TaskEngine::new(metadata, oa, downloader);

    let workspace = temp_dir("task_engine_arxiv_retryable_openalex_chain");
    let tasks_root = workspace.join("tasks");
    let db_path = workspace.join("paperdesk.db");
    let repository = SqliteRepository::new(&db_path);
    repository
        .migrate_to_latest()
        .expect("migrations should apply");

    let (report, artifacts) = engine
        .execute_with_artifacts(ExecuteTaskRequest {
            task_id: "task_arxiv_retryable_chain".to_string(),
            display_name: "arxiv".to_string(),
            tasks_root: tasks_root.to_string_lossy().into_owned(),
            created_at: "2026-04-24T00:00:00Z".to_string(),
            updated_at: "2026-04-24T00:00:01Z".to_string(),
            payload: CreateTaskPayload {
                display_name: "arxiv".to_string(),
                input_source_type: "multiline_text".to_string(),
                raw_input_lines: vec!["10.48550/arXiv.1909.12754".to_string()],
                import_file_name: Some("arxiv-retryable.txt".to_string()),
                runtime_config_override: Some(CreateTaskRuntimeConfigOverride {
                    metadata_concurrency: Some(2),
                    download_concurrency: Some(1),
                    metadata_timeout_secs: Some(15),
                    download_timeout_secs: Some(90),
                    retry_limit: Some(1),
                }),
            },
            runtime_config: runtime_config(),
            control: TaskControl::default(),
        })
        .expect("arxiv chain should complete after a retryable OpenAlex metadata failure");

    assert_eq!(report.task.status, TaskStatus::Completed);
    assert_eq!(report.items[0].state, ItemState::Completed);
    assert_eq!(report.items[0].normalized_doi, doi);
    assert_eq!(
        report
            .audits
            .iter()
            .map(|audit| (audit.provider_name.as_str(), audit.result_status.as_str()))
            .collect::<Vec<_>>(),
        vec![
            ("crossref", "not_found"),
            ("openalex", "http_error"),
            ("arxiv", "ok"),
            ("arxiv", "ok"),
            ("downloader", "ok"),
        ]
    );
    assert_eq!(artifacts.item_artifacts.len(), 1);
    let artifact = &artifacts.item_artifacts[0];
    assert!(artifact.staged_pdf_path.is_some());
    assert_eq!(
        artifact
            .metadata_json
            .as_ref()
            .and_then(|json| json.get("source_provider"))
            .and_then(|value| value.as_str()),
        Some("arxiv")
    );
    assert_eq!(
        artifact
            .source_json
            .as_ref()
            .and_then(|json| json.get("metadata_source"))
            .and_then(|value| value.get("provider"))
            .and_then(|value| value.as_str()),
        Some("arxiv")
    );
    assert_eq!(
        artifact
            .source_json
            .as_ref()
            .and_then(|json| json.get("selected_oa_url"))
            .and_then(|value| value.as_str()),
        Some(arxiv_pdf_url)
    );

    let write_bundle =
        build_task_write_bundle(&report, &artifacts).expect("write bundle should build");
    FixedDualWriteCoordinator::new(repository.clone())
        .persist(&tasks_root, &write_bundle)
        .expect("dual write should commit staged outputs");

    let task_dir = tasks_root.join("task_arxiv_retryable_chain");
    assert!(task_dir
        .join("items")
        .join("001")
        .join("paper.pdf")
        .exists());
}

fn should_use_arxiv_metadata_fallback(
    query: &paperdesk_core::MetadataQuery,
    failure: &paperdesk_core::ProviderFailure,
) -> bool {
    is_supported_arxiv_doi(&query.normalized_doi)
        && should_fallback_after_primary_not_found_or_retryable_supplement_error(
            failure, "crossref", "openalex",
        )
}
