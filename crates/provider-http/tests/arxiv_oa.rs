use paperdesk_core::{
    BackoffPolicy, OALocateQuery, OALocateService, ProviderProfile, ResolvedMetadata,
    RetryBackoffStrategy, RetryPolicy,
};
use provider_http::ArxivOALocator;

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
fn arxiv_oa_locator_generates_pdf_candidate_for_uppercase_doi() {
    let outcome = ArxivOALocator::new(profile())
        .locate_oa(OALocateQuery {
            normalized_doi: "10.48550/arXiv.1909.12754".to_string(),
            metadata: metadata("10.48550/arxiv.1909.12754"),
        })
        .expect("arxiv DOI should produce a PDF candidate");

    assert_eq!(outcome.candidates.len(), 1);
    assert_eq!(
        outcome.candidates[0].url,
        "https://arxiv.org/pdf/1909.12754"
    );
    assert_eq!(outcome.candidates[0].host, "arxiv.org");
    assert_eq!(outcome.candidates[0].source_provider, "arxiv");
    assert_eq!(outcome.candidates[0].priority, 1);
    assert_eq!(outcome.candidates[0].license, None);
    assert_eq!(outcome.candidates[0].version, None);
    assert_eq!(outcome.candidates[0].access_check_status, "ok");
    assert_eq!(outcome.audits.len(), 1);
    assert_eq!(outcome.audits[0].provider_name, "arxiv");
    assert_eq!(outcome.audits[0].result_status, "ok");
    assert_eq!(outcome.audits[0].http_status, None);
}

#[test]
fn arxiv_oa_locator_generates_pdf_candidate_for_lowercase_doi() {
    let outcome = ArxivOALocator::new(profile())
        .locate_oa(OALocateQuery {
            normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
            metadata: metadata("10.48550/arxiv.1909.12754"),
        })
        .expect("lowercase arxiv DOI should produce a PDF candidate");

    assert_eq!(outcome.candidates.len(), 1);
    assert_eq!(
        outcome.candidates[0].url,
        "https://arxiv.org/pdf/1909.12754"
    );
}

#[test]
fn arxiv_oa_locator_preserves_versioned_pdf_url() {
    let outcome = ArxivOALocator::new(profile())
        .locate_oa(OALocateQuery {
            normalized_doi: "10.48550/arxiv.1909.12754v2".to_string(),
            metadata: metadata("10.48550/arxiv.1909.12754v2"),
        })
        .expect("versioned arxiv DOI should produce a versioned PDF candidate");

    assert_eq!(outcome.candidates.len(), 1);
    assert_eq!(
        outcome.candidates[0].url,
        "https://arxiv.org/pdf/1909.12754v2"
    );
}

#[test]
fn arxiv_oa_locator_returns_no_candidate_for_non_arxiv_doi() {
    let outcome = ArxivOALocator::new(profile())
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1000/demo".to_string(),
            metadata: metadata("10.1000/demo"),
        })
        .expect("non-arxiv DOI should return an empty candidate list");

    assert!(outcome.candidates.is_empty());
    assert_eq!(outcome.audits.len(), 1);
    assert_eq!(outcome.audits[0].result_status, "ok");
}

#[test]
fn arxiv_oa_locator_returns_no_candidate_for_legacy_arxiv_id_shapes() {
    let outcome = ArxivOALocator::new(profile())
        .locate_oa(OALocateQuery {
            normalized_doi: "10.48550/arxiv.hep-th/9901001".to_string(),
            metadata: metadata("10.48550/arxiv.hep-th/9901001"),
        })
        .expect("legacy arxiv ids should stay unsupported and return no candidate");

    assert!(outcome.candidates.is_empty());
    assert_eq!(outcome.audits.len(), 1);
    assert_eq!(outcome.audits[0].result_status, "ok");
}

fn metadata(doi: &str) -> ResolvedMetadata {
    ResolvedMetadata {
        doi: doi.to_string(),
        title: "Demo".to_string(),
        authors: vec!["Alice".to_string()],
        first_author: Some("Alice".to_string()),
        year: Some(2024),
        venue: Some("arXiv".to_string()),
        publisher: None,
        source_provider: "arxiv".to_string(),
        source_confidence: 90,
        completeness_score: 85,
        raw_payload_ref: Some("arxiv://id/1909.12754".to_string()),
    }
}
