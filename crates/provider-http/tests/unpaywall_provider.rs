use paperdesk_core::{
    BackoffPolicy, OALocateQuery, OALocateService, ProviderProfile, ResolvedMetadata,
    RetryBackoffStrategy, RetryPolicy,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::UnpaywallOALocator;

fn profile() -> ProviderProfile {
    ProviderProfile {
        provider_name: "unpaywall".to_string(),
        enabled: true,
        contact_email: Some("researcher@example.com".to_string()),
        api_key: None,
        base_url: "https://api.unpaywall.org".to_string(),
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
fn unpaywall_provider_returns_candidates_and_empty_results() {
    let transport = MockHttpTransport::default()
        .with_fixture(
            "GET",
            "https://api.unpaywall.org/10.1000%2Fdemo?email=researcher%40example.com",
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{
                  "best_oa_location": {
                    "url_for_pdf": "https://oa.example.test/paper.pdf",
                    "license": "cc-by",
                    "version": "published"
                  },
                  "oa_locations": []
                }"#
                .to_vec(),
            }),
        )
        .with_fixture(
            "GET",
            "https://api.unpaywall.org/10.1000%2Fnone?email=researcher%40example.com",
            MockResponse::Ok(paperdesk_core::HttpResponse {
                status: 200,
                headers: vec![("content-type".to_string(), "application/json".to_string())],
                body_bytes: br#"{"best_oa_location": null, "oa_locations": []}"#.to_vec(),
            }),
        );

    let provider = UnpaywallOALocator::new(transport.clone(), profile());
    let found = provider
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1000/demo".to_string(),
            metadata: metadata(),
        })
        .expect("candidate should resolve");
    assert_eq!(found.candidates.len(), 1);

    let empty = provider
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1000/none".to_string(),
            metadata: metadata(),
        })
        .expect("empty oa result is still a successful lookup");
    assert!(empty.candidates.is_empty());
}

fn metadata() -> ResolvedMetadata {
    ResolvedMetadata {
        doi: "10.1000/demo".to_string(),
        title: "Demo".to_string(),
        authors: vec!["Alice".to_string()],
        first_author: Some("Alice".to_string()),
        year: Some(2024),
        venue: Some("Venue".to_string()),
        publisher: None,
        source_provider: "crossref".to_string(),
        source_confidence: 95,
        completeness_score: 80,
        raw_payload_ref: None,
    }
}
