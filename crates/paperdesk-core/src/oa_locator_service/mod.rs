use crate::{OACandidate, OALocateOutcome, OALocateQuery, OALocateService, ProviderFailure};

pub struct FixedOALocator<P, F> {
    primary: P,
    fallback: F,
}

impl<P, F> FixedOALocator<P, F> {
    pub fn new(primary: P, fallback: F) -> Self {
        Self { primary, fallback }
    }
}

pub struct ConditionalPrimaryOALocator<P, F, C> {
    primary: P,
    fallback: F,
    should_use_primary: C,
}

impl<P, F, C> ConditionalPrimaryOALocator<P, F, C> {
    pub fn new(primary: P, fallback: F, should_use_primary: C) -> Self {
        Self {
            primary,
            fallback,
            should_use_primary,
        }
    }
}

impl<P, F> OALocateService for FixedOALocator<P, F>
where
    P: OALocateService,
    F: OALocateService,
{
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        match self.primary.locate_oa(query.clone()) {
            Ok(mut primary) if !primary.candidates.is_empty() => {
                primary.candidates = dedupe_candidates(primary.candidates);
                Ok(primary)
            }
            Ok(mut primary) => match self.fallback.locate_oa(query) {
                Ok(fallback) => {
                    primary.audits.extend(fallback.audits);
                    primary.candidates.extend(fallback.candidates);
                    primary.candidates = dedupe_candidates(primary.candidates);
                    Ok(primary)
                }
                Err(failure) => {
                    primary.audits.extend(failure.audits);
                    primary.candidates = dedupe_candidates(primary.candidates);
                    Ok(primary)
                }
            },
            Err(primary_failure) => match self.fallback.locate_oa(query) {
                Ok(mut fallback) => {
                    let mut audits = primary_failure.audits;
                    audits.extend(fallback.audits);
                    fallback.audits = audits;
                    fallback.candidates = dedupe_candidates(fallback.candidates);
                    Ok(fallback)
                }
                Err(fallback_failure) => {
                    let mut audits = primary_failure.audits;
                    audits.extend(fallback_failure.audits);
                    Err(ProviderFailure {
                        error: fallback_failure.error,
                        audits,
                        download_diagnostic: fallback_failure.download_diagnostic,
                    })
                }
            },
        }
    }
}

impl<P, F, C> OALocateService for ConditionalPrimaryOALocator<P, F, C>
where
    P: OALocateService,
    F: OALocateService,
    C: Fn(&OALocateQuery) -> bool + Send + Sync,
{
    fn locate_oa(&self, query: OALocateQuery) -> Result<OALocateOutcome, ProviderFailure> {
        if !(self.should_use_primary)(&query) {
            return self.fallback.locate_oa(query);
        }

        match self.primary.locate_oa(query.clone()) {
            Ok(mut primary) if !primary.candidates.is_empty() => {
                primary.candidates = dedupe_candidates(primary.candidates);
                Ok(primary)
            }
            Ok(mut primary) => match self.fallback.locate_oa(query) {
                Ok(fallback) => {
                    primary.audits.extend(fallback.audits);
                    primary.candidates.extend(fallback.candidates);
                    primary.candidates = dedupe_candidates(primary.candidates);
                    Ok(primary)
                }
                Err(failure) => {
                    primary.audits.extend(failure.audits);
                    primary.candidates = dedupe_candidates(primary.candidates);
                    Ok(primary)
                }
            },
            Err(primary_failure) => match self.fallback.locate_oa(query) {
                Ok(mut fallback) => {
                    let mut audits = primary_failure.audits;
                    audits.extend(fallback.audits);
                    fallback.audits = audits;
                    fallback.candidates = dedupe_candidates(fallback.candidates);
                    Ok(fallback)
                }
                Err(fallback_failure) => {
                    let mut audits = primary_failure.audits;
                    audits.extend(fallback_failure.audits);
                    Err(ProviderFailure {
                        error: fallback_failure.error,
                        audits,
                        download_diagnostic: fallback_failure.download_diagnostic,
                    })
                }
            },
        }
    }
}

fn dedupe_candidates(mut candidates: Vec<OACandidate>) -> Vec<OACandidate> {
    candidates.sort_by_key(|candidate| candidate.priority);
    let mut deduped = Vec::new();
    for candidate in candidates {
        if !deduped
            .iter()
            .any(|existing: &OACandidate| existing.url == candidate.url)
        {
            deduped.push(candidate);
        }
    }
    deduped
}
