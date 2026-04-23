use crate::common::{
    build_user_agent, first_string, joined_author_name, json_body, metadata_completeness_score,
    percent_encode_component,
};
use paperdesk_core::{
    ContractError, FailureCode, FailureStage, HttpRequest, HttpTransport, MetadataQuery,
    MetadataResolutionOutcome, MetadataResolver, ProviderFailure, ProviderKind, ProviderProfile,
    ProviderRunContext, ProviderRunError, ProviderRunSuccess, ProviderRunner, ResolvedMetadata,
};
use serde_json::Value;

pub struct CrossrefMetadataProvider<T> {
    transport: T,
    runner: ProviderRunner,
}

impl<T> CrossrefMetadataProvider<T>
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

impl<T> MetadataResolver for CrossrefMetadataProvider<T>
where
    T: HttpTransport + Send + Sync,
{
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        let request_key = query.normalized_doi.clone();
        let url = format!(
            "{}/works/{}",
            self.runner.profile().base_url,
            percent_encode_component(&query.normalized_doi)
        );
        let user_agent = build_user_agent(self.runner.profile(), "paperdesk-crossref");
        let context = ProviderRunContext {
            provider_name: self.runner.profile().provider_name.clone(),
            provider_kind: ProviderKind::Metadata,
            stage: "resolve_metadata".to_string(),
            failure_stage: FailureStage::MetadataResolution,
            request_key,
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
                        format!("crossref returned 404 for `{}`", query.normalized_doi),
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
                        format!("crossref returned HTTP {}", response.status),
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
                parse_crossref_metadata(&payload, &query.normalized_doi).map_err(|error| {
                    ProviderRunError::new(error, Some(response.status), "parse_error", 1)
                })?;

            Ok(ProviderRunSuccess::ok(metadata, Some(response.status), 1))
        })?;

        Ok(MetadataResolutionOutcome { metadata, audits })
    }
}

fn parse_crossref_metadata(payload: &Value, doi: &str) -> Result<ResolvedMetadata, ContractError> {
    let message = payload.get("message").ok_or_else(|| {
        ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "crossref payload missing `message`",
        )
    })?;

    let title = first_string(message.get("title").unwrap_or(&Value::Null)).ok_or_else(|| {
        ContractError::new(
            FailureCode::MetadataNotFound,
            FailureStage::MetadataResolution,
            "crossref metadata missing title",
        )
    })?;

    let authors = message
        .get("author")
        .and_then(Value::as_array)
        .map(|authors| {
            authors
                .iter()
                .filter_map(joined_author_name)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let first_author = authors.first().cloned();
    let venue = first_string(message.get("container-title").unwrap_or(&Value::Null));
    let publisher = message
        .get("publisher")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    let year = extract_year(message);
    let completeness_score = metadata_completeness_score(
        &title,
        &authors,
        year,
        venue.as_deref(),
        publisher.as_deref(),
    );

    Ok(ResolvedMetadata {
        doi: message
            .get("DOI")
            .and_then(Value::as_str)
            .filter(|value| !value.trim().is_empty())
            .unwrap_or(doi)
            .to_string(),
        title,
        authors,
        first_author,
        year,
        venue,
        publisher,
        source_provider: "crossref".to_string(),
        source_confidence: 95,
        completeness_score,
        raw_payload_ref: Some(format!("crossref://doi/{doi}")),
    })
}

fn extract_year(message: &Value) -> Option<u16> {
    for key in ["published-print", "published-online", "issued", "created"] {
        if let Some(year) = message
            .get(key)
            .and_then(|value| value.get("date-parts"))
            .and_then(Value::as_array)
            .and_then(|parts| parts.first())
            .and_then(Value::as_array)
            .and_then(|parts| parts.first())
            .and_then(Value::as_u64)
        {
            return Some(year as u16);
        }
    }
    None
}
