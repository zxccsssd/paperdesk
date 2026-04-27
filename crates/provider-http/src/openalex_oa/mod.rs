use crate::common::{build_user_agent, host_from_url, json_body, percent_encode_component};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, HttpRequest, HttpTransport, OACandidate,
    OALocateOutcome, OALocateQuery, OALocateService, ProviderFailure, ProviderKind,
    ProviderProfile, ProviderRunContext, ProviderRunError, ProviderRunSuccess, ProviderRunner,
};
use serde_json::Value;

pub struct OpenAlexOALocator<T> {
    transport: T,
    runner: ProviderRunner,
}

impl<T> OpenAlexOALocator<T>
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

impl<T> OALocateService for OpenAlexOALocator<T>
where
    T: HttpTransport + Send + Sync,
{
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        let filter = format!("doi:https://doi.org/{}", query.normalized_doi);
        let mut url = format!(
            "{}/works?filter={}&per-page=1",
            self.runner.profile().base_url,
            percent_encode_component(&filter)
        );
        if let Some(email) = self.runner.profile().contact_email.as_deref() {
            if !email.trim().is_empty() {
                url.push_str("&mailto=");
                url.push_str(&percent_encode_component(email.trim()));
            }
        }
        let user_agent = build_user_agent(self.runner.profile(), "paperdesk-openalex-oa");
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

            if response.status == 404 {
                return Ok(ProviderRunSuccess::ok(Vec::new(), Some(404), 1));
            }
            if response.status >= 400 {
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::InternalError,
                        FailureStage::OaLookup,
                        format!("openalex returned HTTP {}", response.status),
                    ),
                    Some(response.status),
                    "http_error",
                    1,
                ));
            }

            let payload = json_body(&response, FailureStage::OaLookup).map_err(|error| {
                ProviderRunError::new(error, Some(response.status), "parse_error", 1)
            })?;
            let candidates = parse_openalex_candidates(&payload);

            Ok(ProviderRunSuccess::ok(candidates, Some(response.status), 1))
        })?;

        Ok(OALocateOutcome { candidates, audits })
    }
}

fn parse_openalex_candidates(payload: &Value) -> Vec<OACandidate> {
    let mut candidates = Vec::new();
    let Some(work) = payload
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
    else {
        return candidates;
    };

    if let Some(location) = work.get("best_oa_location") {
        if let Some(candidate) = map_openalex_location(location, 1) {
            candidates.push(candidate);
        }
    }

    if let Some(url) = work
        .get("open_access")
        .and_then(|open_access| open_access.get("oa_url"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| value.starts_with("http://") || value.starts_with("https://"))
    {
        let candidate = OACandidate {
            url: url.to_string(),
            host: host_from_url(url),
            license: None,
            version: None,
            source_provider: "openalex".to_string(),
            access_check_status: "ok".to_string(),
            priority: 2,
            candidate_origin: None,
            original_url: None,
        };
        if !candidates
            .iter()
            .any(|existing| existing.url == candidate.url)
        {
            candidates.push(candidate);
        }
    }

    if let Some(locations) = work.get("locations").and_then(Value::as_array) {
        for (index, location) in locations.iter().enumerate() {
            if let Some(candidate) = map_openalex_location(location, (index + 3) as u8) {
                if !candidates
                    .iter()
                    .any(|existing| existing.url == candidate.url)
                {
                    candidates.push(candidate);
                }
            }
        }
    }

    candidates
}

fn map_openalex_location(location: &Value, priority: u8) -> Option<OACandidate> {
    let url = location
        .get("pdf_url")
        .and_then(Value::as_str)
        .or_else(|| location.get("landing_page_url").and_then(Value::as_str))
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
        source_provider: "openalex".to_string(),
        access_check_status: "ok".to_string(),
        priority,
        candidate_origin: None,
        original_url: None,
        url,
    })
}
