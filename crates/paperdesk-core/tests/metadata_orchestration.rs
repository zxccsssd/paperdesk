use paperdesk_core::metadata_service::{
    should_fallback_after_primary_not_found_or_retryable_supplement_error,
    ConditionalMetadataFallback, FixedMetadataOrchestrator,
};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, MetadataQuery, MetadataResolutionOutcome,
    MetadataResolver, ProviderAttemptAudit, ProviderFailure, ProviderKind, ResolvedMetadata,
};

#[derive(Clone)]
struct StubResolver {
    metadata: Option<ResolvedMetadata>,
    failure: Option<ContractError>,
    provider_name: &'static str,
    audits: Vec<ProviderAttemptAudit>,
}

impl MetadataResolver for StubResolver {
    fn resolve_metadata(
        &self,
        _query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        if let Some(error) = &self.failure {
            return Err(ProviderFailure {
                error: error.clone(),
                audits: if self.audits.is_empty() {
                    vec![failure_audit(self.provider_name, error.code)]
                } else {
                    self.audits.clone()
                },
                download_diagnostic: None,
            });
        }

        Ok(MetadataResolutionOutcome {
            metadata: self.metadata.clone().expect("stub metadata should exist"),
            audits: if self.audits.is_empty() {
                vec![success_audit(self.provider_name)]
            } else {
                self.audits.clone()
            },
        })
    }
}

#[test]
fn metadata_orchestrator_only_backfills_missing_fields() {
    let primary = StubResolver {
        provider_name: "crossref",
        failure: None,
        audits: Vec::new(),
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
        audits: Vec::new(),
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
        audits: Vec::new(),
        metadata: None,
    };
    let supplement = StubResolver {
        provider_name: "openalex",
        failure: None,
        audits: Vec::new(),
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
        audits: Vec::new(),
        metadata: None,
    };
    let supplement = StubResolver {
        provider_name: "openalex",
        failure: Some(ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "openalex returned no work result",
        )),
        audits: Vec::new(),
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
        audits: Vec::new(),
        metadata: None,
    };
    let fallback = StubResolver {
        provider_name: "arxiv",
        failure: None,
        audits: Vec::new(),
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
        should_use_single_provider_arxiv_fallback,
    )
    .resolve_metadata(MetadataQuery {
        normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
    })
    .expect("supported arxiv DOI should use fallback");

    assert_eq!(supported.metadata.source_provider, "arxiv");
    assert_eq!(supported.audits.len(), 2);
    assert_eq!(supported.audits[0].provider_name, "openalex");
    assert_eq!(supported.audits[1].provider_name, "arxiv");

    let unsupported = ConditionalMetadataFallback::new(
        primary,
        fallback,
        should_use_single_provider_arxiv_fallback,
    )
    .resolve_metadata(MetadataQuery {
        normalized_doi: "10.1000/demo".to_string(),
    })
    .expect_err("ordinary DOI should not invoke arxiv fallback");

    assert_eq!(unsupported.error.code, FailureCode::MetadataNotFound);
    assert_eq!(unsupported.audits.len(), 1);
    assert_eq!(unsupported.audits[0].provider_name, "openalex");
}

#[test]
fn conditional_metadata_fallback_uses_arxiv_when_openalex_temporary_error_follows_crossref_miss() {
    let primary = StubResolver {
        provider_name: "metadata-primary",
        failure: Some(ContractError::new(
            FailureCode::InternalError,
            FailureStage::MetadataResolution,
            "openalex returned HTTP 429",
        )),
        audits: vec![
            custom_audit(
                "crossref",
                "not_found",
                Some(FailureCode::MetadataNotFound),
                Some(404),
            ),
            custom_audit(
                "openalex",
                "http_error",
                Some(FailureCode::InternalError),
                Some(429),
            ),
        ],
        metadata: None,
    };
    let fallback = StubResolver {
        provider_name: "arxiv",
        failure: None,
        audits: Vec::new(),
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
        should_use_chained_arxiv_fallback,
    )
    .resolve_metadata(MetadataQuery {
        normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
    })
    .expect("supported arxiv DOI should keep going after a retryable OpenAlex failure");

    assert_eq!(supported.metadata.source_provider, "arxiv");
    assert_eq!(supported.audits.len(), 3);
    assert_eq!(
        supported
            .audits
            .iter()
            .map(|audit| audit.provider_name.as_str())
            .collect::<Vec<_>>(),
        vec!["crossref", "openalex", "arxiv"]
    );

    let unsupported =
        ConditionalMetadataFallback::new(primary, fallback, should_use_chained_arxiv_fallback)
            .resolve_metadata(MetadataQuery {
                normalized_doi: "10.1000/demo".to_string(),
            })
            .expect_err("ordinary DOI should still stop on OpenAlex temporary errors");

    assert_eq!(unsupported.error.code, FailureCode::InternalError);
    assert_eq!(unsupported.audits.len(), 2);
    assert_eq!(unsupported.audits[0].provider_name, "crossref");
    assert_eq!(unsupported.audits[1].provider_name, "openalex");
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
    custom_audit(provider_name, "not_found", Some(code), Some(404))
}

fn custom_audit(
    provider_name: &str,
    result_status: &str,
    error_code: Option<FailureCode>,
    http_status: Option<u16>,
) -> ProviderAttemptAudit {
    ProviderAttemptAudit {
        attempt_id: format!("audit-{provider_name}-error"),
        task_id: "task".to_string(),
        item_id: "item".to_string(),
        provider_name: provider_name.to_string(),
        provider_kind: ProviderKind::Metadata,
        stage: "resolve_metadata".to_string(),
        request_key: "10.1000/demo".to_string(),
        http_status,
        result_status: result_status.to_string(),
        error_code,
        latency_ms: 1,
        attempt_no: 1,
        budget_cost: 1,
        started_at: "2026-04-22T00:00:00Z".to_string(),
        finished_at: "2026-04-22T00:00:00Z".to_string(),
    }
}

fn should_use_single_provider_arxiv_fallback(
    query: &MetadataQuery,
    failure: &ProviderFailure,
) -> bool {
    query.normalized_doi.starts_with("10.48550/arxiv.")
        && should_fallback_after_primary_not_found_or_retryable_supplement_error(
            failure, "openalex", "openalex",
        )
}

fn should_use_chained_arxiv_fallback(query: &MetadataQuery, failure: &ProviderFailure) -> bool {
    query.normalized_doi.starts_with("10.48550/arxiv.")
        && should_fallback_after_primary_not_found_or_retryable_supplement_error(
            failure, "crossref", "openalex",
        )
}
