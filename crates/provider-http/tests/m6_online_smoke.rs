use paperdesk_core::metadata_service::FixedMetadataOrchestrator;
use paperdesk_core::oa_locator_service::FixedOALocator;
use paperdesk_core::{
    BackoffPolicy, MetadataQuery, MetadataResolver, OALocateQuery, OALocateService,
    ProviderProfile, RetryBackoffStrategy, RetryPolicy,
};
use provider_http::{
    CrossrefMetadataProvider, OpenAlexMetadataProvider, OpenAlexOALocator, ShellHttpTransport,
    UnpaywallOALocator,
};

#[test]
#[ignore = "M6 online smoke reaches public provider APIs"]
fn m6_online_real_provider_minimal_chain() {
    let doi = std::env::var("PAPERDESK_M6_ONLINE_DOI")
        .unwrap_or_else(|_| "10.1371/journal.pone.0000308".to_string());
    let contact_email = std::env::var("PAPERDESK_CONTACT_EMAIL")
        .unwrap_or_else(|_| "researcher@example.com".to_string());

    let metadata = FixedMetadataOrchestrator::new(
        CrossrefMetadataProvider::new(
            ShellHttpTransport,
            profile("crossref", "https://api.crossref.org", Some(&contact_email)),
        ),
        OpenAlexMetadataProvider::new(
            ShellHttpTransport,
            profile("openalex", "https://api.openalex.org", Some(&contact_email)),
        ),
    )
    .resolve_metadata(MetadataQuery {
        normalized_doi: doi.clone(),
    })
    .expect("real metadata provider chain should resolve the demo DOI");

    assert!(!metadata.metadata.title.trim().is_empty());
    assert!(!metadata.audits.is_empty());

    let oa = FixedOALocator::new(
        UnpaywallOALocator::new(
            ShellHttpTransport,
            profile(
                "unpaywall",
                "https://api.unpaywall.org",
                Some(&contact_email),
            ),
        ),
        OpenAlexOALocator::new(
            ShellHttpTransport,
            profile("openalex", "https://api.openalex.org", Some(&contact_email)),
        ),
    )
    .locate_oa(OALocateQuery {
        normalized_doi: doi,
        metadata: metadata.metadata,
    })
    .expect("real OA provider chain should complete");

    assert!(!oa.audits.is_empty());
}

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
        user_agent_suffix: Some("paperdesk-m6-smoke".to_string()),
    }
}
