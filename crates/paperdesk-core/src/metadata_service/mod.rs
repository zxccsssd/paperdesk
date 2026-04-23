use crate::{
    MetadataQuery, MetadataResolutionOutcome, MetadataResolver, ProviderFailure, ResolvedMetadata,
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

impl<P, S> MetadataResolver for FixedMetadataOrchestrator<P, S>
where
    P: MetadataResolver,
    S: MetadataResolver,
{
    fn resolve_metadata(
        &self,
        query: MetadataQuery,
    ) -> Result<MetadataResolutionOutcome, ProviderFailure> {
        let mut primary = self.primary.resolve_metadata(query.clone())?;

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
