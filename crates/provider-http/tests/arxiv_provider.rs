use paperdesk_core::{
    BackoffPolicy, FailureCode, MetadataQuery, MetadataResolver, ProviderProfile,
    RetryBackoffStrategy, RetryPolicy,
};
use provider_http::mock::{MockHttpTransport, MockResponse};
use provider_http::ArxivMetadataProvider;

fn profile() -> ProviderProfile {
    ProviderProfile {
        provider_name: "arxiv".to_string(),
        enabled: true,
        contact_email: Some("researcher@example.com".to_string()),
        api_key: None,
        base_url: "https://export.arxiv.org/api".to_string(),
        max_concurrency: 1,
        min_request_interval_ms: 3000,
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
fn arxiv_provider_parses_minimal_atom_metadata() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://export.arxiv.org/api/query?id_list=1909.12754",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![(
                "content-type".to_string(),
                "application/atom+xml".to_string(),
            )],
            body_bytes: br#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom">
  <title>ArXiv Query: search_query=</title>
  <entry>
    <id>http://arxiv.org/abs/1909.12754v1</id>
    <updated>2019-09-27T17:54:21Z</updated>
    <published>2019-09-27T17:54:21Z</published>
    <title>
      Sample &amp; Useful Title
    </title>
    <author><name>Alice Smith</name></author>
    <author><name>Bob Zhang</name></author>
    <arxiv:doi>10.1145/should-not-win</arxiv:doi>
  </entry>
</feed>"#
                .to_vec(),
        }),
    );

    let outcome = ArxivMetadataProvider::new(transport, profile())
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
        })
        .expect("arxiv metadata should resolve");

    assert_eq!(outcome.metadata.doi, "10.48550/arxiv.1909.12754");
    assert_eq!(outcome.metadata.title, "Sample & Useful Title");
    assert_eq!(
        outcome.metadata.authors,
        vec!["Alice Smith".to_string(), "Bob Zhang".to_string()]
    );
    assert_eq!(
        outcome.metadata.first_author.as_deref(),
        Some("Alice Smith")
    );
    assert_eq!(outcome.metadata.year, Some(2019));
    assert_eq!(outcome.metadata.venue.as_deref(), Some("arXiv"));
    assert_eq!(outcome.metadata.publisher, None);
    assert_eq!(outcome.metadata.source_provider, "arxiv");
    assert_eq!(outcome.metadata.source_confidence, 90);
    assert_eq!(
        outcome.metadata.raw_payload_ref.as_deref(),
        Some("arxiv://id/1909.12754")
    );
    assert_eq!(outcome.audits.len(), 1);
    assert_eq!(outcome.audits[0].provider_name, "arxiv");
    assert_eq!(outcome.audits[0].result_status, "ok");
}

#[test]
fn arxiv_provider_treats_empty_feed_as_not_found() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://export.arxiv.org/api/query?id_list=1909.12754",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![(
                "content-type".to_string(),
                "application/atom+xml".to_string(),
            )],
            body_bytes: br#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>ArXiv Query: id_list=1909.12754</title>
</feed>"#
                .to_vec(),
        }),
    );

    let failure = ArxivMetadataProvider::new(transport, profile())
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
        })
        .expect_err("empty arxiv feed should map to metadata not found");

    assert_eq!(failure.error.code, FailureCode::MetadataNotFound);
    assert_eq!(failure.audits.len(), 1);
    assert_eq!(failure.audits[0].provider_name, "arxiv");
    assert_eq!(failure.audits[0].result_status, "not_found");
}

#[test]
fn arxiv_provider_maps_malformed_xml_to_parse_error() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://export.arxiv.org/api/query?id_list=1909.12754",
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
    <title>Broken"#
                .to_vec(),
        }),
    );

    let failure = ArxivMetadataProvider::new(transport, profile())
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
        })
        .expect_err("malformed XML should map to parse_error");

    assert_eq!(failure.error.code, FailureCode::InternalError);
    assert_eq!(failure.audits.len(), 1);
    assert_eq!(failure.audits[0].provider_name, "arxiv");
    assert_eq!(failure.audits[0].result_status, "parse_error");
}

#[test]
fn arxiv_provider_keeps_input_doi_instead_of_arxiv_doi_field() {
    let transport = MockHttpTransport::default().with_fixture(
        "GET",
        "https://export.arxiv.org/api/query?id_list=1909.12754",
        MockResponse::Ok(paperdesk_core::HttpResponse {
            status: 200,
            headers: vec![(
                "content-type".to_string(),
                "application/atom+xml".to_string(),
            )],
            body_bytes: br#"<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom" xmlns:arxiv="http://arxiv.org/schemas/atom">
  <entry>
    <published>2019-09-27T17:54:21Z</published>
    <title>Canonical title</title>
    <author><name>Alice Smith</name></author>
    <arxiv:doi>10.1145/not-the-input-doi</arxiv:doi>
  </entry>
</feed>"#
                .to_vec(),
        }),
    );

    let outcome = ArxivMetadataProvider::new(transport, profile())
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
        })
        .expect("arxiv metadata should resolve");

    assert_eq!(outcome.metadata.doi, "10.48550/arxiv.1909.12754");
}

#[test]
fn arxiv_provider_rejects_unsupported_old_style_ids_without_success() {
    let failure = ArxivMetadataProvider::new(MockHttpTransport::default(), profile())
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.48550/arxiv.hep-th/9901001".to_string(),
        })
        .expect_err("old-style arxiv ids should not resolve");

    assert_eq!(failure.error.code, FailureCode::MetadataNotFound);
    assert_eq!(failure.audits.len(), 1);
    assert_eq!(failure.audits[0].provider_name, "arxiv");
    assert_eq!(failure.audits[0].result_status, "not_found");
}
