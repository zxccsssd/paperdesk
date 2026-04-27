mod common;

use common::temp_dir;
use paperdesk_core::{
    BackoffPolicy, PdfDownloadQuery, PdfDownloadService, ProviderProfile, RetryBackoffStrategy,
    RetryPolicy,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::HttpPdfDownloader;

fn profile() -> ProviderProfile {
    ProviderProfile {
        provider_name: "downloader".to_string(),
        enabled: true,
        contact_email: Some("download@example.com".to_string()),
        api_key: None,
        base_url: "https://example.test".to_string(),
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

#[test]
fn http_pdf_downloader_stages_valid_pdf_payload() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://example.test/paper.pdf",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "application/pdf".to_string())],
            body_bytes: b"%PDF-1.7 happy path".to_vec(),
        }),
    );
    let downloader = HttpPdfDownloader::new(transport, profile());
    let workspace = temp_dir("pdf_download_service");
    let staged = workspace.join("paper.pdf.part");

    let outcome = downloader
        .download_pdf(PdfDownloadQuery {
            url: "https://example.test/paper.pdf".to_string(),
            temp_path: staged.to_string_lossy().into_owned(),
            timeout_secs: 30,
        })
        .expect("valid PDF should stage");

    assert!(staged.exists());
    assert!(outcome.result.validated_as_pdf);
    assert_eq!(outcome.result.http_status, 200);
    assert_eq!(outcome.result.sha256.len(), 64);
}

#[test]
fn http_pdf_downloader_accepts_pdf_payload_with_embedded_403_text() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://example.test/paper-with-number.pdf",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "application/pdf".to_string())],
            body_bytes: b"%PDF-1.7\n1 0 obj\n(ordinary page text 403)\nendobj".to_vec(),
        }),
    );
    let downloader = HttpPdfDownloader::new(transport, profile());
    let workspace = temp_dir("pdf_download_embedded_403");
    let staged = workspace.join("paper.pdf.part");

    let outcome = downloader
        .download_pdf(PdfDownloadQuery {
            url: "https://example.test/paper-with-number.pdf".to_string(),
            temp_path: staged.to_string_lossy().into_owned(),
            timeout_secs: 30,
        })
        .expect("valid PDF should not be rejected for embedded text");

    assert!(staged.exists());
    assert!(outcome.result.validated_as_pdf);
    assert_eq!(outcome.result.http_status, 200);
}

#[test]
fn http_pdf_downloader_rejects_html_login_page() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://example.test/login",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "text/html".to_string())],
            body_bytes: b"<html>login required</html>".to_vec(),
        }),
    );
    let downloader = HttpPdfDownloader::new(transport, profile());
    let workspace = temp_dir("pdf_download_html");
    let staged = workspace.join("paper.pdf.part");

    let failure = downloader
        .download_pdf(PdfDownloadQuery {
            url: "https://example.test/login".to_string(),
            temp_path: staged.to_string_lossy().into_owned(),
            timeout_secs: 30,
        })
        .expect_err("html page should be rejected");

    assert_eq!(
        failure.error.code,
        paperdesk_core::FailureCode::PdfInvalidContent
    );
    let diagnostic = failure
        .download_diagnostic
        .expect("html failure should include download diagnostics");
    assert_eq!(diagnostic.http_status, 200);
    assert_eq!(diagnostic.mime_type, "text/html");
    assert_eq!(diagnostic.body_prefix_kind, "html");
    assert!(!staged.exists());
}

#[test]
fn http_pdf_downloader_rejects_site_challenge_page() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://example.test/challenge.pdf",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "text/html".to_string())],
            body_bytes:
                b"<html><title>Preparing to download ...</title><script>POW_CHALLENGE='x'</script></html>"
                    .to_vec(),
        }),
    );
    let downloader = HttpPdfDownloader::new(transport, profile());
    let workspace = temp_dir("pdf_download_site_challenge");
    let staged = workspace.join("paper.pdf.part");

    let failure = downloader
        .download_pdf(PdfDownloadQuery {
            url: "https://example.test/challenge.pdf".to_string(),
            temp_path: staged.to_string_lossy().into_owned(),
            timeout_secs: 30,
        })
        .expect_err("site challenge page should be rejected");

    assert_eq!(
        failure.error.code,
        paperdesk_core::FailureCode::PdfInvalidContent
    );
    assert!(failure.error.message.contains("site security challenge"));
    let diagnostic = failure
        .download_diagnostic
        .expect("challenge failure should include download diagnostics");
    assert_eq!(diagnostic.http_status, 200);
    assert_eq!(diagnostic.body_prefix_kind, "site_challenge");
    assert!(!staged.exists());
}

#[test]
fn http_pdf_downloader_reports_forbidden_site_challenge() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://example.test/forbidden.pdf",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 403,
            headers: vec![("content-type".to_string(), "text/html".to_string())],
            body_bytes: "<html><title>security verification</title></html>"
                .as_bytes()
                .to_vec(),
        }),
    );
    let downloader = HttpPdfDownloader::new(transport, profile());
    let workspace = temp_dir("pdf_download_forbidden_challenge");
    let staged = workspace.join("paper.pdf.part");

    let failure = downloader
        .download_pdf(PdfDownloadQuery {
            url: "https://example.test/forbidden.pdf".to_string(),
            temp_path: staged.to_string_lossy().into_owned(),
            timeout_secs: 30,
        })
        .expect_err("forbidden site challenge should be rejected");

    assert_eq!(
        failure.error.code,
        paperdesk_core::FailureCode::PdfForbidden
    );
    assert!(failure.error.message.contains("site security challenge"));
    let diagnostic = failure
        .download_diagnostic
        .expect("forbidden challenge should include download diagnostics");
    assert_eq!(diagnostic.http_status, 403);
    assert_eq!(diagnostic.body_prefix_kind, "site_challenge");
    assert!(!staged.exists());
}
