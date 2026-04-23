use paperdesk_core::{
    BackoffPolicy, PdfDownloadQuery, PdfDownloadService, ProviderProfile, RetryBackoffStrategy,
    RetryPolicy,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::HttpPdfDownloader;
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

fn profile() -> ProviderProfile {
    ProviderProfile {
        provider_name: "downloader".to_string(),
        enabled: true,
        contact_email: Some("researcher@example.com".to_string()),
        api_key: None,
        base_url: "https://download.example.test".to_string(),
        max_concurrency: 1,
        min_request_interval_ms: 0,
        retry_policy: RetryPolicy {
            max_attempts: 1,
            retryable_status_codes: vec![429, 500, 503],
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
fn downloader_writes_staged_pdf_and_exposes_sha256() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://download.example.test/paper.pdf",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "application/pdf".to_string())],
            body_bytes: b"%PDF-1.7 provider-http downloader".to_vec(),
        }),
    );
    let downloader = HttpPdfDownloader::new(transport, profile());
    let temp_root = std::env::temp_dir().join(format!(
        "paperdesk_provider_http_{}",
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("time should be after epoch")
            .as_nanos()
    ));
    fs::create_dir_all(&temp_root).expect("temp root should exist");
    let staged = temp_root.join("paper.pdf.part");

    let outcome = downloader
        .download_pdf(PdfDownloadQuery {
            url: "https://download.example.test/paper.pdf".to_string(),
            temp_path: staged.to_string_lossy().into_owned(),
            timeout_secs: 30,
        })
        .expect("downloader should stage pdf");

    assert!(staged.exists());
    assert!(outcome.result.validated_as_pdf);
    assert_eq!(outcome.result.sha256.len(), 64);
}
