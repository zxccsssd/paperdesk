use crate::fixtures::{
    DOI_FAKE_PDF, DOI_FORBIDDEN, DOI_INTERRUPTED, DOI_NO_OA, DOI_SUCCESS, URL_FAKE_PDF,
    URL_FORBIDDEN, URL_INTERRUPTED, URL_SUCCESS,
};
use paperdesk_core::{
    ContractError, DownloadResult, FailureCode, FailureStage, HealthCheckResult, HttpRequest,
    HttpTransport, LlmInvokeRequest, LlmInvokeResponse, LlmProvider, LlmProviderConfig,
    MetadataProvider, MetadataQuery, OACandidate, OALocateQuery, OALocatorProvider,
    PdfDownloadQuery, PdfDownloader, ProviderAttemptAudit, ProviderKind, ResolvedMetadata,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use std::sync::Arc;

#[derive(Clone)]
pub struct FakeProviderSuite {
    pub metadata: FakeMetadataProvider,
    pub oa_locator: FakeOALocatorProvider,
    pub pdf_downloader: FakePdfDownloader,
}

impl Default for FakeProviderSuite {
    fn default() -> Self {
        let transport = Arc::new(build_mock_transport());
        Self {
            metadata: FakeMetadataProvider,
            oa_locator: FakeOALocatorProvider,
            pdf_downloader: FakePdfDownloader::new(transport),
        }
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FakeMetadataProvider;

impl MetadataProvider for FakeMetadataProvider {
    fn resolve_by_doi(
        &self,
        query: MetadataQuery,
    ) -> Result<(ResolvedMetadata, ProviderAttemptAudit), ContractError> {
        let metadata = match query.normalized_doi.as_str() {
            DOI_SUCCESS => build_metadata(DOI_SUCCESS, "Nature paper"),
            DOI_NO_OA => build_metadata(DOI_NO_OA, "ACM paper without OA"),
            DOI_FORBIDDEN => build_metadata(DOI_FORBIDDEN, "Forbidden PDF fixture"),
            DOI_FAKE_PDF => build_metadata(DOI_FAKE_PDF, "Fake PDF fixture"),
            DOI_INTERRUPTED => build_metadata(DOI_INTERRUPTED, "Interrupted download fixture"),
            other => {
                return Err(ContractError::new(
                    FailureCode::MetadataNotFound,
                    FailureStage::MetadataResolution,
                    format!("no fake metadata fixture for `{other}`"),
                ))
            }
        };

        Ok((
            metadata,
            build_audit(
                "fake-metadata",
                ProviderKind::Metadata,
                &query.normalized_doi,
                Some(200),
            ),
        ))
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FakeOALocatorProvider;

impl OALocatorProvider for FakeOALocatorProvider {
    fn locate(
        &self,
        query: OALocateQuery,
    ) -> Result<(Vec<OACandidate>, ProviderAttemptAudit), ContractError> {
        let candidates = match query.normalized_doi.as_str() {
            DOI_SUCCESS => vec![build_candidate(URL_SUCCESS)],
            DOI_NO_OA => Vec::new(),
            DOI_FORBIDDEN => vec![build_candidate(URL_FORBIDDEN)],
            DOI_FAKE_PDF => vec![build_candidate(URL_FAKE_PDF)],
            DOI_INTERRUPTED => vec![build_candidate(URL_INTERRUPTED)],
            _ => Vec::new(),
        };

        Ok((
            candidates,
            build_audit(
                "fake-oa-locator",
                ProviderKind::OaLocator,
                &query.normalized_doi,
                Some(200),
            ),
        ))
    }
}

#[derive(Clone)]
pub struct FakePdfDownloader {
    transport: Arc<dyn HttpTransport + Send + Sync>,
}

impl FakePdfDownloader {
    pub fn new(transport: Arc<dyn HttpTransport + Send + Sync>) -> Self {
        Self { transport }
    }
}

impl PdfDownloader for FakePdfDownloader {
    fn download(
        &self,
        query: PdfDownloadQuery,
    ) -> Result<(DownloadResult, ProviderAttemptAudit), ContractError> {
        let response = self.transport.execute(HttpRequest {
            method: "GET".to_string(),
            url: query.url.clone(),
            headers: Vec::new(),
        })?;

        let download = if response.status == 403 {
            DownloadResult {
                final_url: query.url.clone(),
                http_status: 403,
                mime_type: "text/html".to_string(),
                file_size: response.body_bytes.len() as u64,
                sha256: pseudo_sha256_hex(&response.body_bytes),
                saved_path: query.temp_path.clone(),
                validated_as_pdf: false,
                error_code: Some(FailureCode::PdfForbidden),
            }
        } else if looks_like_html(&response.body_bytes)
            || !response.body_bytes.starts_with(b"%PDF-")
        {
            DownloadResult {
                final_url: query.url.clone(),
                http_status: response.status,
                mime_type: "text/html".to_string(),
                file_size: response.body_bytes.len() as u64,
                sha256: pseudo_sha256_hex(&response.body_bytes),
                saved_path: query.temp_path.clone(),
                validated_as_pdf: false,
                error_code: Some(FailureCode::PdfInvalidContent),
            }
        } else {
            DownloadResult {
                final_url: query.url.clone(),
                http_status: response.status,
                mime_type: "application/pdf".to_string(),
                file_size: response.body_bytes.len() as u64,
                sha256: pseudo_sha256_hex(&response.body_bytes),
                saved_path: query.temp_path,
                validated_as_pdf: true,
                error_code: None,
            }
        };

        Ok((
            download,
            build_audit(
                "fake-pdf-downloader",
                ProviderKind::PdfDownloader,
                &query.url,
                Some(response.status),
            ),
        ))
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct FakeLlmProvider;

impl LlmProvider for FakeLlmProvider {
    fn health_check(&self, config: LlmProviderConfig) -> Result<HealthCheckResult, ContractError> {
        Ok(HealthCheckResult {
            ok: config.enabled,
            provider_name: "fake-llm".to_string(),
            checked_at: "2026-04-22T00:00:00Z".to_string(),
            message: "fake health check ok".to_string(),
        })
    }

    fn invoke(&self, request: LlmInvokeRequest) -> Result<LlmInvokeResponse, ContractError> {
        Ok(LlmInvokeResponse {
            output_text: format!("fake response for {}", request.prompt),
        })
    }
}

fn build_mock_transport() -> MockHttpTransport {
    MockHttpTransport::default()
        .with_fixture(
            "GET",
            URL_SUCCESS,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/pdf".to_string())],
                body_bytes: b"%PDF-1.7 happy path".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            URL_FORBIDDEN,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 403,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html><title>403</title></html>".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            URL_FAKE_PDF,
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "text/html".to_string())],
                body_bytes: b"<html>login required</html>".to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            URL_INTERRUPTED,
            MockResponse::Err(ContractError::new(
                FailureCode::DownloadInterrupted,
                FailureStage::PdfDownload,
                "mock interrupted download",
            )),
        )
}

fn build_metadata(doi: &str, title: &str) -> ResolvedMetadata {
    ResolvedMetadata {
        doi: doi.to_string(),
        title: title.to_string(),
        authors: vec!["Alice".to_string(), "Bob".to_string()],
        first_author: Some("Alice".to_string()),
        year: Some(2026),
        venue: Some("Fixture Venue".to_string()),
        publisher: Some("Fixture Publisher".to_string()),
        source_provider: "fake-metadata".to_string(),
        source_confidence: 100,
        completeness_score: 95,
        raw_payload_ref: Some("fixtures://metadata".to_string()),
    }
}

fn build_candidate(url: &str) -> OACandidate {
    OACandidate {
        url: url.to_string(),
        host: "fixtures.paperdesk.test".to_string(),
        license: Some("cc-by".to_string()),
        version: Some("published".to_string()),
        source_provider: "fake-oa-locator".to_string(),
        access_check_status: "ok".to_string(),
        priority: 1,
        candidate_origin: None,
        original_url: None,
    }
}

fn build_audit(
    provider_name: &str,
    provider_kind: ProviderKind,
    request_key: &str,
    http_status: Option<u16>,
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
        result_status: "ok".to_string(),
        error_code: None,
        latency_ms: 1,
        attempt_no: 1,
        budget_cost: 1,
        started_at: "2026-04-22T00:00:00Z".to_string(),
        finished_at: "2026-04-22T00:00:01Z".to_string(),
    }
}

fn looks_like_html(bytes: &[u8]) -> bool {
    let prefix = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    prefix.starts_with("<html") || prefix.contains("login") || prefix.contains("403")
}

fn pseudo_sha256_hex(bytes: &[u8]) -> String {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    format!("{hash:016x}").repeat(4)
}
