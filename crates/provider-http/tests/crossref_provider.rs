use paperdesk_core::{
    BackoffPolicy, MetadataQuery, MetadataResolver, ProviderProfile, RetryBackoffStrategy,
    RetryPolicy,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::CrossrefMetadataProvider;

fn profile() -> ProviderProfile {
    ProviderProfile {
        provider_name: "crossref".to_string(),
        enabled: true,
        contact_email: Some("researcher@example.com".to_string()),
        api_key: None,
        base_url: "https://api.crossref.org".to_string(),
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

#[test]
fn crossref_provider_normalizes_metadata() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://api.crossref.org/works/10.1000%2Fdemo",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![("content-type".to_string(), "application/json".to_string())],
            body_bytes: br#"{
              "message": {
                "DOI": "10.1000/demo",
                "title": ["Crossref Title"],
                "author": [{"given":"Alice","family":"Smith"}],
                "container-title": ["Nature"],
                "publisher": "Nature Publishing Group",
                "issued": {"date-parts": [[2024]]}
              }
            }"#
            .to_vec(),
        }),
    );

    let outcome = CrossrefMetadataProvider::new(transport, profile())
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.1000/demo".to_string(),
        })
        .expect("crossref metadata should resolve");

    assert_eq!(outcome.metadata.doi, "10.1000/demo");
    assert_eq!(outcome.metadata.title, "Crossref Title");
    assert_eq!(outcome.metadata.year, Some(2024));
    assert_eq!(outcome.metadata.venue.as_deref(), Some("Nature"));
    assert_eq!(outcome.audits.len(), 1);
}
