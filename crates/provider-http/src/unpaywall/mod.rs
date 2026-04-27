use crate::common::{
    build_user_agent, effective_url, host_from_url, json_body, percent_encode_component,
};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, HttpRequest, HttpTransport, OACandidate,
    OALocateOutcome, OALocateQuery, OALocateService, ProviderFailure, ProviderKind,
    ProviderProfile, ProviderRunContext, ProviderRunError, ProviderRunSuccess, ProviderRunner,
};
use serde_json::Value;

pub struct UnpaywallOALocator<T> {
    transport: T,
    runner: ProviderRunner,
}

impl<T> UnpaywallOALocator<T>
where
    T: HttpTransport + Send + Sync,
{
    pub fn new(transport: T, profile: ProviderProfile) -> Self {
        Self {
            transport,
            runner: ProviderRunner::new(profile),
        }
    }
}

impl<T> OALocateService for UnpaywallOALocator<T>
where
    T: HttpTransport + Send + Sync,
{
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        let email = self
            .runner
            .profile()
            .contact_email
            .clone()
            .filter(|value| !value.trim().is_empty())
            .ok_or_else(|| {
                ProviderFailure::new(ContractError::new(
                    FailureCode::InternalError,
                    FailureStage::OaLookup,
                    "unpaywall requires contact_email in provider profile",
                ))
            })?;
        let url = format!(
            "{}/{}?email={}",
            self.runner.profile().base_url,
            percent_encode_component(&query.normalized_doi),
            percent_encode_component(&email)
        );
        let user_agent = build_user_agent(self.runner.profile(), "paperdesk-unpaywall");
        let context = ProviderRunContext {
            provider_name: self.runner.profile().provider_name.clone(),
            provider_kind: ProviderKind::OaLocator,
            stage: "search_oa".to_string(),
            failure_stage: FailureStage::OaLookup,
            request_key: query.normalized_doi.clone(),
            budget_cost: 1,
        };

        let (candidates, audits) = self.runner.execute(context, |attempt_no| {
            let _ = attempt_no;
            let response = self
                .transport
                .execute(HttpRequest {
                    method: "GET".to_string(),
                    url: url.clone(),
                    headers: vec![
                        ("Accept".to_string(), "application/json".to_string()),
                        ("User-Agent".to_string(), user_agent.clone()),
                    ],
                })
                .map_err(|error| ProviderRunError::new(error, None, "transport_error", 1))?;

            if response.status >= 400 && response.status != 404 {
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::InternalError,
                        FailureStage::OaLookup,
                        format!("unpaywall returned HTTP {}", response.status),
                    ),
                    Some(response.status),
                    "http_error",
                    1,
                ));
            }

            let payload = json_body(&response, FailureStage::OaLookup).map_err(|error| {
                ProviderRunError::new(error, Some(response.status), "parse_error", 1)
            })?;
            let candidates = parse_unpaywall_candidates(&payload, &effective_url(&response, &url));

            Ok(ProviderRunSuccess::ok(candidates, Some(response.status), 1))
        })?;

        Ok(OALocateOutcome { candidates, audits })
    }
}

fn parse_unpaywall_candidates(payload: &Value, final_url: &str) -> Vec<OACandidate> {
    let mut candidates = Vec::new();

    if let Some(best) = payload.get("best_oa_location") {
        if let Some(candidate) = map_unpaywall_location(best, 1) {
            candidates.push(candidate);
        }
    }

    if let Some(locations) = payload.get("oa_locations").and_then(Value::as_array) {
        for (index, location) in locations.iter().enumerate() {
            if let Some(candidate) = map_unpaywall_location(location, (index + 2) as u8) {
                if !candidates
                    .iter()
                    .any(|existing| existing.url == candidate.url)
                {
                    candidates.push(candidate);
                }
            }
        }
    }

    if candidates.is_empty() {
        let _ = final_url;
    }

    candidates
}

fn map_unpaywall_location(location: &Value, priority: u8) -> Option<OACandidate> {
    let url = location
        .get("url_for_pdf")
        .and_then(Value::as_str)
        .or_else(|| location.get("url").and_then(Value::as_str))
        .map(str::trim)
        .filter(|value| value.starts_with("http://") || value.starts_with("https://"))?
        .to_string();

    Some(OACandidate {
        host: host_from_url(&url),
        license: location
            .get("license")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        version: location
            .get("version")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string),
        source_provider: "unpaywall".to_string(),
        access_check_status: "ok".to_string(),
        priority,
        candidate_origin: None,
        original_url: None,
        url,
    })
}
