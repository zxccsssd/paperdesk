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
            candidate_origin: None,
            original_url: None,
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

#[test]
fn oa_candidates_sort_pdf_links_before_landing_pages_and_doi_resolvers() {
    let primary = StubLocator {
        candidates: vec![
            candidate_with_host("https://doi.org/10.1000/demo", "doi.org", 1),
            candidate_with_host(
                "https://publisher.example.test/article",
                "publisher.example.test",
                2,
            ),
            candidate_with_host(
                "https://journals.plos.org/plosone/article/file?id=10.1000/demo&type=printable",
                "journals.plos.org",
                3,
            ),
            candidate_with_host(
                "https://publisher.example.test/article-pdf/123/demo.pdf",
                "publisher.example.test",
                4,
            ),
        ],
        fail: false,
        provider_name: "unpaywall",
    };
    let fallback = StubLocator {
        candidates: Vec::new(),
        fail: false,
        provider_name: "openalex",
    };

    let outcome = FixedOALocator::new(primary, fallback)
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1000/demo".to_string(),
            metadata: metadata(),
        })
        .expect("primary candidates should be sorted");

    assert_eq!(
        outcome
            .candidates
            .iter()
            .map(|candidate| candidate.url.as_str())
            .collect::<Vec<_>>(),
        vec![
            "https://publisher.example.test/article-pdf/123/demo.pdf",
            "https://journals.plos.org/plosone/article/file?id=10.1000/demo&type=printable",
            "https://publisher.example.test/article",
            "https://doi.org/10.1000/demo",
        ]
    );
}

#[test]
fn plos_landing_page_candidate_adds_printable_pdf_candidate() {
    let primary = StubLocator {
        candidates: vec![candidate_with_host(
            "https://journals.plos.org/plosone/article?id=10.1371/journal.pone.0309052",
            "journals.plos.org",
            2,
        )],
        fail: false,
        provider_name: "openalex",
    };
    let fallback = StubLocator {
        candidates: Vec::new(),
        fail: false,
        provider_name: "unpaywall",
    };

    let outcome = FixedOALocator::new(primary, fallback)
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1371/journal.pone.0309052".to_string(),
            metadata: metadata(),
        })
        .expect("PLOS landing page should be normalized");

    assert_eq!(
        outcome.candidates[0].url,
        "https://journals.plos.org/plosone/article/file?id=10.1371/journal.pone.0309052&type=printable"
    );
    assert_eq!(
        outcome.candidates[0].candidate_origin.as_deref(),
        Some("normalized_from_landing_page")
    );
    assert_eq!(
        outcome.candidates[0].original_url.as_deref(),
        Some("https://journals.plos.org/plosone/article?id=10.1371/journal.pone.0309052")
    );
}

#[test]
fn plos_doi_resolver_candidate_adds_printable_pdf_before_resolver() {
    let primary = StubLocator {
        candidates: vec![candidate_with_host(
            "https://doi.org/10.1371/journal.pone.0309052",
            "doi.org",
            1,
        )],
        fail: false,
        provider_name: "openalex",
    };
    let fallback = StubLocator {
        candidates: Vec::new(),
        fail: false,
        provider_name: "unpaywall",
    };

    let outcome = FixedOALocator::new(primary, fallback)
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1371/journal.pone.0309052".to_string(),
            metadata: metadata(),
        })
        .expect("PLOS DOI should be normalized");

    assert_eq!(
        outcome
            .candidates
            .iter()
            .map(|candidate| candidate.url.as_str())
            .collect::<Vec<_>>(),
        vec![
            "https://journals.plos.org/plosone/article/file?id=10.1371/journal.pone.0309052&type=printable",
            "https://doi.org/10.1371/journal.pone.0309052",
        ]
    );
    assert_eq!(
        outcome.candidates[0].candidate_origin.as_deref(),
        Some("normalized_from_plos_doi")
    );
}

#[test]
fn mdpi_article_page_candidate_adds_pdf_candidate() {
    let primary = StubLocator {
        candidates: vec![candidate_with_host(
            "https://www.mdpi.com/2077-0472/15/3/332/",
            "www.mdpi.com",
            2,
        )],
        fail: false,
        provider_name: "openalex",
    };
    let fallback = StubLocator {
        candidates: Vec::new(),
        fail: false,
        provider_name: "unpaywall",
    };

    let outcome = FixedOALocator::new(primary, fallback)
        .locate_oa(OALocateQuery {
            normalized_doi: "10.3390/agriculture15030332".to_string(),
            metadata: metadata(),
        })
        .expect("MDPI article page should be normalized");

    assert_eq!(
        outcome
            .candidates
            .iter()
            .map(|candidate| candidate.url.as_str())
            .collect::<Vec<_>>(),
        vec![
            "https://www.mdpi.com/2077-0472/15/3/332/pdf",
            "https://www.mdpi.com/2077-0472/15/3/332/",
        ]
    );
    assert_eq!(
        outcome.candidates[0].candidate_origin.as_deref(),
        Some("normalized_from_landing_page")
    );
}

#[test]
fn legacy_ncbi_pmc_article_candidate_adds_canonical_pdf_candidate() {
    let primary = StubLocator {
        candidates: vec![candidate_with_host(
            "https://www.ncbi.nlm.nih.gov/pmc/articles/3077984",
            "www.ncbi.nlm.nih.gov",
            2,
        )],
        fail: false,
        provider_name: "unpaywall",
    };
    let fallback = StubLocator {
        candidates: Vec::new(),
        fail: false,
        provider_name: "openalex",
    };

    let outcome = FixedOALocator::new(primary, fallback)
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1093/aob/mcq264".to_string(),
            metadata: metadata(),
        })
        .expect("legacy NCBI PMC article page should be normalized");

    assert_eq!(
        outcome
            .candidates
            .iter()
            .map(|candidate| candidate.url.as_str())
            .collect::<Vec<_>>(),
        vec![
            "https://pmc.ncbi.nlm.nih.gov/articles/PMC3077984/pdf/",
            "https://www.ncbi.nlm.nih.gov/pmc/articles/3077984",
        ]
    );
    assert_eq!(
        outcome.candidates[0].candidate_origin.as_deref(),
        Some("normalized_from_landing_page")
    );
    assert_eq!(
        outcome.candidates[0].original_url.as_deref(),
        Some("https://www.ncbi.nlm.nih.gov/pmc/articles/3077984")
    );
}

#[test]
fn oxford_forbidden_candidate_is_not_public_pdf_normalized() {
    let primary = StubLocator {
        candidates: vec![candidate_with_host(
            "https://doi.org/10.1093/jxb/erp345",
            "doi.org",
            1,
        )],
        fail: false,
        provider_name: "openalex",
    };
    let fallback = StubLocator {
        candidates: Vec::new(),
        fail: false,
        provider_name: "unpaywall",
    };

    let outcome = FixedOALocator::new(primary, fallback)
        .locate_oa(OALocateQuery {
            normalized_doi: "10.1093/jxb/erp345".to_string(),
            metadata: metadata(),
        })
        .expect("Oxford DOI resolver should remain unchanged");

    assert_eq!(outcome.candidates.len(), 1);
    assert_eq!(
        outcome.candidates[0].url,
        "https://doi.org/10.1093/jxb/erp345"
    );
    assert_eq!(outcome.candidates[0].candidate_origin, None);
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
    candidate_with_host(url, "fallback.test", priority)
}

fn candidate_with_host(url: &str, host: &str, priority: u8) -> OACandidate {
    OACandidate {
        url: url.to_string(),
        host: host.to_string(),
        license: Some("cc-by".to_string()),
        version: Some("published".to_string()),
        source_provider: "openalex".to_string(),
        access_check_status: "ok".to_string(),
        priority,
        candidate_origin: None,
        original_url: None,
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
