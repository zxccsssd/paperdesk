use crate::common::{extract_arxiv_id_from_doi, is_supported_arxiv_doi};
use paperdesk_core::{
    OACandidate, OALocateOutcome, OALocateQuery, OALocateService, ProviderFailure, ProviderKind,
    ProviderProfile, ProviderRunContext, ProviderRunSuccess, ProviderRunner,
};

pub struct ArxivOALocator {
    runner: ProviderRunner,
}

impl ArxivOALocator {
    pub fn new(profile: ProviderProfile) -> Self {
        Self {
            runner: ProviderRunner::new(profile),
        }
    }
}

impl OALocateService for ArxivOALocator {
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        let normalized_doi = query.normalized_doi.trim().to_ascii_lowercase();
        let context = ProviderRunContext {
            provider_name: self.runner.profile().provider_name.clone(),
            provider_kind: ProviderKind::OaLocator,
            stage: "search_oa".to_string(),
            failure_stage: paperdesk_core::FailureStage::OaLookup,
            request_key: normalized_doi.clone(),
            budget_cost: 1,
        };

        let (candidates, audits) = self.runner.execute(context, |attempt_no| {
            let _ = attempt_no;

            let candidates = if is_supported_arxiv_doi(&normalized_doi) {
                extract_arxiv_id_from_doi(&normalized_doi)
                    .map(|arxiv_id| vec![build_candidate(&arxiv_id)])
                    .unwrap_or_default()
            } else {
                Vec::new()
            };

            Ok(ProviderRunSuccess::ok(candidates, None, 1))
        })?;

        Ok(OALocateOutcome { candidates, audits })
    }
}

fn build_candidate(arxiv_id: &str) -> OACandidate {
    OACandidate {
        url: format!("https://arxiv.org/pdf/{arxiv_id}"),
        host: "arxiv.org".to_string(),
        license: None,
        version: None,
        source_provider: "arxiv".to_string(),
        access_check_status: "ok".to_string(),
        priority: 1,
        candidate_origin: None,
        original_url: None,
    }
}
