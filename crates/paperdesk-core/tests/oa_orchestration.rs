use paperdesk_core::oa_locator_service::{ConditionalPrimaryOALocator, FixedOALocator};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, OACandidate, OALocateOutcome, OALocateQuery,
    OALocateService, ProviderAttemptAudit, ProviderFailure, ProviderKind, ResolvedMetadata,
};

#[derive(Clone)]
struct StubLocator {
    candidates: Vec<OACandidate>,
    fail: bool,
    provider_name: &'static str,
}

impl OALocateService for StubLocator {
    fn locate_oa(&self, _query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        if self.fail {
            return Err(ProviderFailure {
                error: ContractError::new(
                    FailureCode::InternalError,
                    FailureStage::OaLookup,
                    "oa provider failed",
                ),
                audits: vec![audit(self.provider_name)],
                download_diagnostic: None,
            });
        }

        Ok(OALocateOutcome {
            candidates: self.candidates.clone(),
            audits: vec![audit(self.provider_name)],
        })
    }
}

#[test]
fn oa_orchestrator_falls_back_when_primary_returns_no_candidates() {
    let primary = StubLocator {
        candidates: Vec::new(),
        fail: false,
        provider_name: "unpaywall",
    };
    let fallback = StubLocator {
        candidates: vec![candidate("https://fallback.test/paper.pdf", 1)],
        fail: false,
        provider_name: "openalex",
    };

    let outcome = FixedOALocator::new(primary, fallback)
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1000/demo".to_string(),
            metadata: metadata(),
        })
        .expect("fallback should provide candidate");

    assert_eq!(outcome.candidates.len(), 1);
    assert_eq!(outcome.candidates[0].source_provider, "openalex");
    assert_eq!(outcome.audits.len(), 2);
}

#[test]
fn conditional_oa_orchestrator_uses_arxiv_primary_only_for_supported_doi() {
    let arxiv = StubLocator {
        candidates: vec![OACandidate {
            url: "https://arxiv.org/pdf/1909.12754".to_string(),
            host: "arxiv.org".to_string(),
            license: None,
            version: None,
            source_provider: "arxiv".to_string(),
            access_check_status: "ok".to_string(),
            priority: 1,
        }],
        fail: false,
        provider_name: "arxiv",
    };
    let fallback = StubLocator {
        candidates: vec![candidate("https://fallback.test/paper.pdf", 2)],
        fail: false,
        provider_name: "openalex",
    };

    let supported = ConditionalPrimaryOALocator::new(
        arxiv.clone(),
        fallback.clone(),
        |query: &OALocateQuery| query.normalized_doi.starts_with("10.48550/arxiv."),
    )
    .locate_oa(OALocateQuery {
        normalized_doi: "10.48550/arxiv.1909.12754".to_string(),
        metadata: metadata(),
    })
    .expect("arxiv DOI should use arxiv primary");

    assert_eq!(supported.candidates.len(), 1);
    assert_eq!(supported.candidates[0].source_provider, "arxiv");
    assert_eq!(supported.audits.len(), 1);
    assert_eq!(supported.audits[0].provider_name, "arxiv");

    let ordinary = ConditionalPrimaryOALocator::new(arxiv, fallback, |query: &OALocateQuery| {
        query.normalized_doi.starts_with("10.48550/arxiv.")
    })
    .locate_oa(OALocateQuery {
        normalized_doi: "10.1000/demo".to_string(),
        metadata: metadata(),
    })
    .expect("ordinary DOI should bypass arxiv primary");

    assert_eq!(ordinary.candidates.len(), 1);
    assert_eq!(ordinary.candidates[0].source_provider, "openalex");
    assert_eq!(ordinary.audits.len(), 1);
    assert_eq!(ordinary.audits[0].provider_name, "openalex");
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

fn candidate(url: &str, priority: u8) -> OACandidate {
    OACandidate {
        url: url.to_string(),
        host: "fallback.test".to_string(),
        license: Some("cc-by".to_string()),
        version: Some("published".to_string()),
        source_provider: "openalex".to_string(),
        access_check_status: "ok".to_string(),
        priority,
    }
}

fn audit(provider_name: &str) -> ProviderAttemptAudit {
    ProviderAttemptAudit {
        attempt_id: format!("audit-{provider_name}"),
        task_id: "task".to_string(),
        item_id: "item".to_string(),
        provider_name: provider_name.to_string(),
        provider_kind: ProviderKind::OaLocator,
        stage: "search_oa".to_string(),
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
