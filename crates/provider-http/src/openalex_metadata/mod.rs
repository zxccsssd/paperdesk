use crate::common::{
    build_user_agent, first_string, json_body, metadata_completeness_score,
    percent_encode_component,
};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, HttpRequest, HttpTransport, MetadataQuery,
    MetadataResolutionOutcome, MetadataResolver, ProviderFailure, ProviderKind, ProviderProfile,
    ProviderRunContext, ProviderRunError, ProviderRunSuccess, ProviderRunner, ResolvedMetadata,
};
use serde_json::Value;

pub struct OpenAlexMetadataProvider<T> {
    transport: T,
    runner: ProviderRunner,
}

impl<T> OpenAlexMetadataProvider<T>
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

impl<T> MetadataResolver for OpenAlexMetadataProvider<T>
where
    T: HttpTransport + Send + Sync,
{
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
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
        let user_agent = build_user_agent(self.runner.profile(), "paperdesk-openalex");
        let context = ProviderRunContext {
            provider_name: self.runner.profile().provider_name.clone(),
            provider_kind: ProviderKind::Metadata,
            stage: "resolve_metadata".to_string(),
            failure_stage: FailureStage::MetadataResolution,
            request_key: query.normalized_doi.clone(),
            budget_cost: 1,
        };

        let (metadata, audits) = self.runner.execute(context, |attempt_no| {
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
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::MetadataNotFound,
                        FailureStage::MetadataResolution,
                        format!("openalex returned 404 for `{}`", query.normalized_doi),
                    ),
                    Some(404),
                    "not_found",
                    1,
                ));
            }
            if response.status >= 400 {
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::InternalError,
                        FailureStage::MetadataResolution,
                        format!("openalex returned HTTP {}", response.status),
                    ),
                    Some(response.status),
                    "http_error",
                    1,
                ));
            }

            let payload =
                json_body(&response, FailureStage::MetadataResolution).map_err(|error| {
                    ProviderRunError::new(error, Some(response.status), "parse_error", 1)
                })?;
            let metadata =
                parse_openalex_metadata(&payload, &query.normalized_doi).map_err(|error| {
                    ProviderRunError::new(
                        error.clone(),
                        Some(response.status),
                        metadata_result_status(&error),
                        1,
                    )
                })?;

            Ok(ProviderRunSuccess::ok(metadata, Some(response.status), 1))
        })?;

        Ok(MetadataResolutionOutcome { metadata, audits })
    }
}

fn metadata_result_status(error: &ContractError) -> &'static str {
    match error.code {
        FailureCode::MetadataNotFound => "not_found",
        _ => "parse_error",
    }
}

fn parse_openalex_metadata(payload: &Value, doi: &str) -> Result<ResolvedMetadata, ContractError> {
    let work = payload
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .ok_or_else(|| {
            ContractError::new(
                FailureCode::MetadataNotFound,
                FailureStage::MetadataResolution,
                "openalex returned no work result",
            )
        })?;

    let title = work
        .get("display_name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            ContractError::new(
                FailureCode::MetadataNotFound,
                FailureStage::MetadataResolution,
                "openalex metadata missing display_name",
            )
        })?
        .to_string();

    let authors = work
        .get("authorships")
        .and_then(Value::as_array)
        .map(|authorships| {
            authorships
                .iter()
                .filter_map(|authorship| {
                    authorship
                        .get("author")
                        .and_then(|author| author.get("display_name"))
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(str::to_string)
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let first_author = authors.first().cloned();
    let year = work
        .get("publication_year")
        .and_then(Value::as_u64)
        .map(|value| value as u16);
    let venue = work
        .get("primary_location")
        .and_then(|location| location.get("source"))
        .and_then(|source| source.get("display_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| first_string(work.get("host_venue").unwrap_or(&Value::Null)));
    let publisher = work
        .get("primary_location")
        .and_then(|location| location.get("source"))
        .and_then(|source| source.get("host_organization_name"))
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let completeness_score = metadata_completeness_score(
        &title,
        &authors,
        year,
        venue.as_deref(),
        publisher.as_deref(),
    );

    Ok(ResolvedMetadata {
        doi: work
            .get("doi")
            .and_then(Value::as_str)
            .and_then(|value| value.rsplit('/').next())
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(doi)
            .to_string(),
        title,
        authors,
        first_author,
        year,
        venue,
        publisher,
        source_provider: "openalex".to_string(),
        source_confidence: 85,
        completeness_score,
        raw_payload_ref: Some(format!("openalex://doi/{doi}")),
    })
}
