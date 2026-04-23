use paperdesk_core::{
    BackoffPolicy, MetadataQuery, MetadataResolver, OALocateQuery, OALocateService,
    ProviderProfile, ResolvedMetadata, RetryBackoffStrategy, RetryPolicy,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::{OpenAlexMetadataProvider, OpenAlexOALocator};

fn profile() -> ProviderProfile {
    ProviderProfile {
        provider_name: "openalex".to_string(),
        enabled: true,
        contact_email: Some("researcher@example.com".to_string()),
        api_key: None,
        base_url: "https://api.openalex.org".to_string(),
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
fn openalex_metadata_and_oa_providers_parse_payloads() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://api.openalex.org/works?filter=doi%3Ahttps%3A%2F%2Fdoi.org%2F10.1000%2Fdemo&per-page=1&mailto=researcher%40example.com",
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
                },
                "best_oa_location": {
                  "pdf_url": "https://oa.example.test/paper.pdf",
                  "license": "cc-by",
                  "version": "published"
                }
              }]
            }"#
            .to_vec(),
        }),
    );

    let metadata = OpenAlexMetadataProvider::new(transport.clone(), profile())
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.1000/demo".to_string(),
        })
        .expect("metadata should parse");
    assert_eq!(metadata.metadata.title, "OpenAlex Title");
    assert_eq!(
        metadata.metadata.publisher.as_deref(),
        Some("OpenAlex Publisher")
    );

    let oa = OpenAlexOALocator::new(transport, profile())
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1000/demo".to_string(),
            metadata: sample_metadata(),
        })
        .expect("oa candidate should parse");
    assert_eq!(oa.candidates.len(), 1);
    assert_eq!(oa.candidates[0].url, "https://oa.example.test/paper.pdf");
}

fn sample_metadata() -> ResolvedMetadata {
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
