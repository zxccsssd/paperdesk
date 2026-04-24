use paperdesk_core::metadata_service::{ConditionalMetadataFallback, FixedMetadataOrchestrator};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, MetadataQuery, MetadataResolutionOutcome,
    MetadataResolver, ProviderAttemptAudit, ProviderFailure, ProviderKind, ResolvedMetadata,
};

#[derive(Clone)]
struct StubResolver {
    metadata: Option<ResolvedMetadata>,
    failure: Option<ContractError>,
    provider_name: &'static str,
}

impl MetadataResolver for StubResolver {
    fn resolve_metadata(
        &self,
        _query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        if let Some(error) = &self.failure {
            return Err(ProviderFailure {
                error: error.clone(),
                audits: vec![failure_audit(self.provider_name, error.code)],
                download_diagnostic: None,
            });
        }

        Ok(MetadataResolutionOutcome {
            metadata: self.metadata.clone().expect("stub metadata should exist"),
            audits: vec![success_audit(self.provider_name)],
        })
    }
}

#[test]
fn metadata_orchestrator_only_backfills_missing_fields() {
    let primary = StubResolver {
        provider_name: "crossref",
        failure: None,
        metadata: Some(ResolvedMetadata {
            doi: "10.1000/demo".to_string(),
            title: "Primary Title".to_string(),
            authors: vec!["Alice".to_string()],
            first_author: Some("Alice".to_string()),
            year: None,
            venue: None,
            publisher: None,
            source_provider: "crossref".to_string(),
            source_confidence: 90,
            completeness_score: 50,
            raw_payload_ref: Some("crossref://demo".to_string()),
        }),
    };
    let supplement = StubResolver {
        provider_name: "openalex",
        failure: None,
        metadata: Some(ResolvedMetadata {
            doi: "10.1000/demo".to_string(),
            title: "Supplement Title".to_string(),
            authors: vec!["Alice".to_string(), "Bob".to_string()],
            first_author: Some("Alice".to_string()),
            year: Some(2024),
            venue: Some("Venue".to_string()),
            publisher: Some("Publisher".to_string()),
            source_provider: "openalex".to_string(),
            source_confidence: 80,
            completeness_score: 90,
            raw_payload_ref: Some("openalex://demo".to_string()),
        }),
    };

    let outcome = FixedMetadataOrchestrator::new(primary, supplement)
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.1000/demo".to_string(),
        })
        .expect("orchestrated metadata should resolve");

    assert_eq!(outcome.metadata.title, "Primary Title");
    assert_eq!(outcome.metadata.year, Some(2024));
    assert_eq!(outcome.metadata.venue.as_deref(), Some("Venue"));
    assert_eq!(outcome.metadata.publisher.as_deref(), Some("Publisher"));
    assert_eq!(outcome.metadata.source_provider, "crossref");
    assert_eq!(outcome.audits.len(), 2);
}

#[test]
fn metadata_orchestrator_falls_back_when_primary_returns_not_found() {
    let primary = StubResolver {
        provider_name: "crossref",
        failure: Some(ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "crossref returned 404",
        )),
        metadata: None,
    };
    let supplement = StubResolver {
        provider_name: "openalex",
        failure: None,
        metadata: Some(ResolvedMetadata {
            doi: "10.1000/demo".to_string(),
            title: "OpenAlex Title".to_string(),
            authors: vec!["Alice".to_string()],
            first_author: Some("Alice".to_string()),
            year: Some(2024),
            venue: Some("Venue".to_string()),
            publisher: Some("Publisher".to_string()),
            source_provider: "openalex".to_string(),
            source_confidence: 80,
            completeness_score: 90,
            raw_payload_ref: Some("openalex://demo".to_string()),
        }),
    };

    let outcome = FixedMetadataOrchestrator::new(primary, supplement)
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.1000/demo".to_string(),
        })
        .expect("supplement should resolve metadata after primary not found");

    assert_eq!(outcome.metadata.source_provider, "openalex");
    assert_eq!(outcome.audits.len(), 2);
    assert_eq!(outcome.audits[0].provider_name, "crossref");
    assert_eq!(outcome.audits[1].provider_name, "openalex");
}

#[test]
fn metadata_orchestrator_returns_terminal_not_found_after_all_providers_miss() {
    let primary = StubResolver {
        provider_name: "crossref",
        failure: Some(ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "crossref returned 404",
        )),
        metadata: None,
    };
    let supplement = StubResolver {
        provider_name: "openalex",
        failure: Some(ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "openalex returned no work result",
        )),
        metadata: None,
    };

    let failure = FixedMetadataOrchestrator::new(primary, supplement)
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.1000/demo".to_string(),
        })
        .expect_err("all configured providers should report terminal metadata not found");

    assert_eq!(failure.error.code, FailureCode::MetadataNotFound);
    assert_eq!(
        failure.error.message,
        "metadata not found from configured providers for `10.1000/demo`"
    );
    assert_eq!(failure.audits.len(), 2);
    assert_eq!(failure.audits[0].provider_name, "crossref");
    assert_eq!(failure.audits[1].provider_name, "openalex");
}

#[test]
fn conditional_metadata_fallback_only_uses_arxiv_for_supported_doi() {
    let primary = StubResolver {
        provider_name: "openalex",
        failure: Some(ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "openalex returned no work result",
        )),
        metadata: None,
    };
    let fallback = StubResolver {
        provider_name: "arxiv",
        failure: None,
        metadata: Some(ResolvedMetadata {
            doi: "10.48550/arxiv.1909.12754".to_string(),
            title: "Arxiv Title".to_string(),
            authors: vec!["Alice".to_string()],
            first_author: Some("Alice".to_string()),
            year: Some(2019),
            venue: Some("arXiv".to_string()),
            publisher: None,
            source_provider: "arxiv".to_string(),
            source_confidence: 90,
            completeness_score: 85,
            raw_payload_ref: Some("arxiv://id/1909.12754".to_string()),
        }),
    };

    let supported = ConditionalMetadataFallback::new(
        primary.clone(),
        fallback.clone(),
        |query: &MetadataQuery| query.normalized_doi.starts_with("10.48550/arxiv."),
    )
    .resolve_metadata(MetadataQuery {
        normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
    })
    .expect("supported arxiv DOI should use fallback");

    assert_eq!(supported.metadata.source_provider, "arxiv");
    assert_eq!(supported.audits.len(), 2);
    assert_eq!(supported.audits[0].provider_name, "openalex");
    assert_eq!(supported.audits[1].provider_name, "arxiv");

    let unsupported =
        ConditionalMetadataFallback::new(primary, fallback, |query: &MetadataQuery| {
            query.normalized_doi.starts_with("10.48550/arxiv.")
        })
        .resolve_metadata(MetadataQuery {
            normalized_doi: "10.1000/demo".to_string(),
        })
        .expect_err("ordinary DOI should not invoke arxiv fallback");

    assert_eq!(unsupported.error.code, FailureCode::MetadataNotFound);
    assert_eq!(unsupported.audits.len(), 1);
    assert_eq!(unsupported.audits[0].provider_name, "openalex");
}

fn success_audit(provider_name: &str) -> ProviderAttemptAudit {
    ProviderAttemptAudit {
        attempt_id: format!("audit-{provider_name}"),
        task_id: "task".to_string(),
        item_id: "item".to_string(),
        provider_name: provider_name.to_string(),
        provider_kind: ProviderKind::Metadata,
        stage: "resolve_metadata".to_string(),
        request_key: "10.1000/demo".to_string(),
        http_status: Some(200),
        result_status: "ok".to_string(),
        error_code: None,
        latency_ms: 1,
        attempt_no: 1,
        budget_cost: 1,
        started_at: "2026-04-22T00:00:00Z".to_string(),
        finished_at: "2026-04-22T00:00:00Z".to_string(),
    }
}

fn failure_audit(provider_name: &str, code: FailureCode) -> ProviderAttemptAudit {
    ProviderAttemptAudit {
        attempt_id: format!("audit-{provider_name}-error"),
        task_id: "task".to_string(),
        item_id: "item".to_string(),
        provider_name: provider_name.to_string(),
        provider_kind: ProviderKind::Metadata,
        stage: "resolve_metadata".to_string(),
        request_key: "10.1000/demo".to_string(),
        http_status: Some(404),
        result_status: "not_found".to_string(),
        error_code: Some(code),
        latency_ms: 1,
        attempt_no: 1,
        budget_cost: 1,
        started_at: "2026-04-22T00:00:00Z".to_string(),
        finished_at: "2026-04-22T00:00:00Z".to_string(),
    }
}
