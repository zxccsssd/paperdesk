use crate::{
    ContractError, FailureCode, FailureStage, MetadataQuery, MetadataResolutionOutcome,
    MetadataResolver, ProviderFailure, ResolvedMetadata,
};

pub struct FixedMetadataOrchestrator<P, S> {
    primary: P,
    supplement: S,
}

impl<P, S> FixedMetadataOrchestrator<P, S> {
    pub fn new(primary: P, supplement: S) -> Self {
        Self {
            primary,
            supplement,
        }
    }
}

pub struct ConditionalMetadataFallback<P, S, C> {
    primary: P,
    fallback: S,
    should_use_fallback: C,
}

impl<P, S, C> ConditionalMetadataFallback<P, S, C> {
    pub fn new(primary: P, fallback: S, should_use_fallback: C) -> Self {
        Self {
            primary,
            fallback,
            should_use_fallback,
        }
    }
}

impl<P, S> MetadataResolver for FixedMetadataOrchestrator<P, S>
where
    P: MetadataResolver,
    S: MetadataResolver,
{
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        let mut primary = match self.primary.resolve_metadata(query.clone()) {
            Ok(primary) => primary,
            Err(primary_failure) if is_metadata_not_found(&primary_failure.error) => {
                return match self.supplement.resolve_metadata(query.clone()) {
                    Ok(mut supplement) => {
                        let mut audits = primary_failure.audits;
                        audits.extend(supplement.audits);
                        supplement.audits = audits;
                        Ok(supplement)
                    }
                    Err(supplement_failure) => {
                        let mut audits = primary_failure.audits;
                        audits.extend(supplement_failure.audits);
                        let error = if is_metadata_not_found(&supplement_failure.error) {
                            all_providers_not_found_error(&query.normalized_doi)
                        } else {
                            supplement_failure.error
                        };
                        Err(ProviderFailure {
                            error,
                            audits,
                            download_diagnostic: supplement_failure.download_diagnostic,
                        })
                    }
                };
            }
            Err(primary_failure) => return Err(primary_failure),
        };

        if needs_enrichment(&primary.metadata) {
            match self.supplement.resolve_metadata(query) {
                Ok(supplement) => {
                    merge_missing_fields(&mut primary.metadata, &supplement.metadata);
                    primary.audits.extend(supplement.audits);
                }
                Err(failure) => {
                    primary.audits.extend(failure.audits);
                }
            }
        }

        Ok(primary)
    }
}

impl<P, S, C> MetadataResolver for ConditionalMetadataFallback<P, S, C>
where
    P: MetadataResolver,
    S: MetadataResolver,
    C: for<'a, 'b> Fn(&'a MetadataQuery, &'b ProviderFailure) -> bool + Send + Sync,
{
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        match self.primary.resolve_metadata(query.clone()) {
            Ok(primary) => Ok(primary),
            Err(primary_failure) => {
                if !(self.should_use_fallback)(&query, &primary_failure) {
                    return Err(primary_failure);
                }

                match self.fallback.resolve_metadata(query.clone()) {
                    Ok(mut fallback) => {
                        let mut audits = primary_failure.audits;
                        audits.extend(fallback.audits);
                        fallback.audits = audits;
                        Ok(fallback)
                    }
                    Err(fallback_failure) => {
                        let mut audits = primary_failure.audits;
                        audits.extend(fallback_failure.audits);
                        let error = if is_metadata_not_found(&fallback_failure.error) {
                            all_providers_not_found_error(&query.normalized_doi)
                        } else {
                            fallback_failure.error
                        };
                        Err(ProviderFailure {
                            error,
                            audits,
                            download_diagnostic: fallback_failure.download_diagnostic,
                        })
                    }
                }
            }
        }
    }
}

fn is_metadata_not_found(error: &ContractError) -> bool {
    error.code == FailureCode::MetadataNotFound
}

pub fn should_fallback_after_primary_not_found_or_retryable_supplement_error(
    failure: &ProviderFailure,
    primary_provider: &str,
    supplement_provider: &str,
) -> bool {
    if is_metadata_not_found(&failure.error) {
        return true;
    }

    let saw_primary_not_found = failure.audits.iter().any(|audit| {
        audit.provider_name.eq_ignore_ascii_case(primary_provider)
            && audit.result_status == "not_found"
            && audit.error_code == Some(FailureCode::MetadataNotFound)
    });
    if !saw_primary_not_found {
        return false;
    }

    failure
        .audits
        .iter()
        .rev()
        .find(|audit| {
            audit
                .provider_name
                .eq_ignore_ascii_case(supplement_provider)
        })
        .map(is_retryable_temporary_attempt)
        .unwrap_or(false)
}

fn is_retryable_temporary_attempt(audit: &crate::ProviderAttemptAudit) -> bool {
    matches!(audit.result_status.as_str(), "transport_error")
        || (audit.result_status == "http_error" && is_retryable_http_status(audit.http_status))
}

fn is_retryable_http_status(status: Option<u16>) -> bool {
    matches!(status, Some(408 | 409 | 425 | 429 | 500 | 502 | 503 | 504))
}

fn all_providers_not_found_error(doi: &str) -> ContractError {
    ContractError::new(
        FailureCode::MetadataNotFound,
        FailureStage::MetadataResolution,
        format!("metadata not found from configured providers for `{doi}`"),
    )
}

fn needs_enrichment(metadata: &ResolvedMetadata) -> bool {
    metadata.authors.is_empty()
        || metadata.year.is_none()
        || metadata.venue.is_none()
        || metadata.publisher.is_none()
}

fn merge_missing_fields(target: &mut ResolvedMetadata, supplement: &ResolvedMetadata) {
    if target.title.trim().is_empty() && !supplement.title.trim().is_empty() {
        target.title = supplement.title.clone();
    }
    if target.authors.is_empty() && !supplement.authors.is_empty() {
        target.authors = supplement.authors.clone();
    }
    if target.first_author.is_none() {
        target.first_author = supplement.first_author.clone();
    }
    if target.year.is_none() {
        target.year = supplement.year;
    }
    if target.venue.is_none() {
        target.venue = supplement.venue.clone();
    }
    if target.publisher.is_none() {
        target.publisher = supplement.publisher.clone();
    }
    if target.raw_payload_ref.is_none() {
        target.raw_payload_ref = supplement.raw_payload_ref.clone();
    }
    target.source_confidence = target.source_confidence.max(supplement.source_confidence);
    target.completeness_score = target.completeness_score.max(supplement.completeness_score);
}
