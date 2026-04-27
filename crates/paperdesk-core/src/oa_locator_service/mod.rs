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
        let normalized_doi = query.normalized_doi.clone();
        match self.primary.locate_oa(query.clone()) {
            Ok(mut primary) if !primary.candidates.is_empty() => {
                primary.candidates = finalize_candidates(primary.candidates, &normalized_doi);
                Ok(primary)
            }
            Ok(mut primary) => match self.fallback.locate_oa(query) {
                Ok(fallback) => {
                    primary.audits.extend(fallback.audits);
                    primary.candidates.extend(fallback.candidates);
                    primary.candidates = finalize_candidates(primary.candidates, &normalized_doi);
                    Ok(primary)
                }
                Err(failure) => {
                    primary.audits.extend(failure.audits);
                    primary.candidates = finalize_candidates(primary.candidates, &normalized_doi);
                    Ok(primary)
                }
            },
            Err(primary_failure) => match self.fallback.locate_oa(query) {
                Ok(mut fallback) => {
                    let mut audits = primary_failure.audits;
                    audits.extend(fallback.audits);
                    fallback.audits = audits;
                    fallback.candidates = finalize_candidates(fallback.candidates, &normalized_doi);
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
        let normalized_doi = query.normalized_doi.clone();
        if !(self.should_use_primary)(&query) {
            return self.fallback.locate_oa(query).map(|mut outcome| {
                outcome.candidates = finalize_candidates(outcome.candidates, &normalized_doi);
                outcome
            });
        }

        match self.primary.locate_oa(query.clone()) {
            Ok(mut primary) if !primary.candidates.is_empty() => {
                primary.candidates = finalize_candidates(primary.candidates, &normalized_doi);
                Ok(primary)
            }
            Ok(mut primary) => match self.fallback.locate_oa(query) {
                Ok(fallback) => {
                    primary.audits.extend(fallback.audits);
                    primary.candidates.extend(fallback.candidates);
                    primary.candidates = finalize_candidates(primary.candidates, &normalized_doi);
                    Ok(primary)
                }
                Err(failure) => {
                    primary.audits.extend(failure.audits);
                    primary.candidates = finalize_candidates(primary.candidates, &normalized_doi);
                    Ok(primary)
                }
            },
            Err(primary_failure) => match self.fallback.locate_oa(query) {
                Ok(mut fallback) => {
                    let mut audits = primary_failure.audits;
                    audits.extend(fallback.audits);
                    fallback.audits = audits;
                    fallback.candidates = finalize_candidates(fallback.candidates, &normalized_doi);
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

fn finalize_candidates(candidates: Vec<OACandidate>, normalized_doi: &str) -> Vec<OACandidate> {
    let mut expanded = Vec::new();
    for candidate in candidates {
        expanded.extend(normalized_public_pdf_candidates(&candidate, normalized_doi));
        expanded.push(candidate);
    }
    dedupe_candidates(expanded)
}

fn dedupe_candidates(mut candidates: Vec<OACandidate>) -> Vec<OACandidate> {
    candidates.sort_by_key(|candidate| (candidate_quality_rank(candidate), candidate.priority));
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

fn normalized_public_pdf_candidates(
    candidate: &OACandidate,
    normalized_doi: &str,
) -> Vec<OACandidate> {
    let mut candidates = Vec::new();
    if let Some(url) = plos_pdf_url(candidate, normalized_doi) {
        candidates.push(derived_candidate(
            candidate,
            url,
            if is_doi_resolver(
                &candidate.host.trim().to_ascii_lowercase(),
                &candidate.url.trim().to_ascii_lowercase(),
            ) {
                "normalized_from_plos_doi"
            } else {
                "normalized_from_landing_page"
            },
        ));
    }
    if let Some(url) = mdpi_pdf_url(candidate) {
        candidates.push(derived_candidate(
            candidate,
            url,
            "normalized_from_landing_page",
        ));
    }
    if let Some(url) = pmc_pdf_url(candidate) {
        candidates.push(derived_candidate(
            candidate,
            url,
            "normalized_from_landing_page",
        ));
    }
    if let Some(url) = frontiers_pdf_url(candidate) {
        candidates.push(derived_candidate(
            candidate,
            url,
            "normalized_from_landing_page",
        ));
    }

    candidates
}

fn derived_candidate(candidate: &OACandidate, url: String, candidate_origin: &str) -> OACandidate {
    OACandidate {
        url: url.clone(),
        host: host_from_url(&url),
        license: candidate.license.clone(),
        version: candidate.version.clone(),
        source_provider: candidate.source_provider.clone(),
        access_check_status: candidate.access_check_status.clone(),
        priority: candidate.priority.saturating_sub(1),
        candidate_origin: Some(candidate_origin.to_string()),
        original_url: Some(candidate.url.clone()),
    }
}

fn plos_pdf_url(candidate: &OACandidate, normalized_doi: &str) -> Option<String> {
    let host = candidate.host.trim().to_ascii_lowercase();
    let url = candidate.url.trim();
    let lower_url = url.to_ascii_lowercase();

    if (host == "doi.org" || host == "dx.doi.org") && normalized_doi.starts_with("10.1371/") {
        let journal_path = plos_journal_path_from_doi(normalized_doi)?;
        return Some(format!(
            "https://journals.plos.org/{journal_path}/article/file?id={normalized_doi}&type=printable"
        ));
    }

    if host != "journals.plos.org" || !lower_url.contains("/article") {
        return None;
    }
    if lower_url.contains("/article/file") {
        return None;
    }

    let journal_path = lower_url
        .split("journals.plos.org/")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .filter(|value| !value.is_empty())?;
    let doi = query_param(url, "id").unwrap_or(normalized_doi);
    if doi.trim().is_empty() {
        return None;
    }

    Some(format!(
        "https://journals.plos.org/{journal_path}/article/file?id={doi}&type=printable"
    ))
}

fn mdpi_pdf_url(candidate: &OACandidate) -> Option<String> {
    let host = candidate.host.trim().to_ascii_lowercase();
    if !host.ends_with("mdpi.com") {
        return None;
    }

    let base = strip_query_and_fragment(candidate.url.trim()).trim_end_matches('/');
    let lower_base = base.to_ascii_lowercase();
    if lower_base.ends_with("/pdf") || lower_base.contains("/pdf/") {
        return None;
    }
    if !base
        .split("://")
        .nth(1)
        .and_then(|rest| rest.split_once('/'))
        .map(|(_, path)| path.split('/').filter(|part| !part.is_empty()).count() >= 4)
        .unwrap_or(false)
    {
        return None;
    }

    Some(format!("{base}/pdf"))
}

fn pmc_pdf_url(candidate: &OACandidate) -> Option<String> {
    let host = candidate.host.trim().to_ascii_lowercase();
    if host != "pmc.ncbi.nlm.nih.gov"
        && host != "www.ncbi.nlm.nih.gov"
        && host != "ncbi.nlm.nih.gov"
    {
        return None;
    }

    let base = strip_query_and_fragment(candidate.url.trim()).trim_end_matches('/');
    let lower_base = base.to_ascii_lowercase();
    if lower_base.contains("/pdf") {
        return None;
    }

    let marker = if host == "pmc.ncbi.nlm.nih.gov" {
        "/articles/"
    } else {
        "/pmc/articles/"
    };
    let article_index = lower_base.find(marker)?;
    let raw_pmc_id = base[article_index + marker.len()..].split('/').next()?;
    let pmc_id = normalize_pmc_id(raw_pmc_id)?;

    Some(format!(
        "https://pmc.ncbi.nlm.nih.gov/articles/{pmc_id}/pdf/"
    ))
}

fn frontiers_pdf_url(candidate: &OACandidate) -> Option<String> {
    let host = candidate.host.trim().to_ascii_lowercase();
    if !host.ends_with("frontiersin.org") {
        return None;
    }

    let base = strip_query_and_fragment(candidate.url.trim()).trim_end_matches('/');
    let lower_base = base.to_ascii_lowercase();
    if lower_base.ends_with("/pdf") || lower_base.contains("/pdf/") {
        return None;
    }
    if !lower_base.contains("/articles/") {
        return None;
    }
    if lower_base.ends_with("/full") {
        return Some(format!("{}/pdf", &base[..base.len() - "/full".len()]));
    }

    Some(format!("{base}/pdf"))
}

fn plos_journal_path_from_doi(normalized_doi: &str) -> Option<&'static str> {
    if normalized_doi.contains("journal.pone.") {
        return Some("plosone");
    }
    if normalized_doi.contains("journal.pbio.") {
        return Some("plosbiology");
    }
    if normalized_doi.contains("journal.pmed.") {
        return Some("plosmedicine");
    }
    if normalized_doi.contains("journal.pcbi.") {
        return Some("ploscompbiol");
    }
    if normalized_doi.contains("journal.pgen.") {
        return Some("plosgenetics");
    }
    if normalized_doi.contains("journal.ppat.") {
        return Some("plospathogens");
    }
    if normalized_doi.contains("journal.pntd.") {
        return Some("plosntds");
    }

    None
}

fn candidate_quality_rank(candidate: &OACandidate) -> u8 {
    let url = candidate.url.trim().to_ascii_lowercase();
    let host = candidate.host.trim().to_ascii_lowercase();

    if is_pdf_url(&url) {
        return 0;
    }
    if is_known_public_pdf_link(&host, &url) {
        return 1;
    }
    if is_doi_resolver(&host, &url) {
        return 3;
    }

    2
}

fn is_pdf_url(url: &str) -> bool {
    url_path_and_query(url)
        .map(|path| {
            path.contains(".pdf")
                || path.contains("/pdf")
                || path.contains("article-pdf")
                || path.contains("full.pdf")
        })
        .unwrap_or(false)
}

fn is_known_public_pdf_link(host: &str, url: &str) -> bool {
    if host == "journals.plos.org" {
        return url.contains("/article/file") || url.contains("type=printable");
    }
    if host.ends_with("mdpi.com") {
        return url.contains("/pdf");
    }
    if host == "pmc.ncbi.nlm.nih.gov" {
        return url.contains("/pdf/") || url.contains(".pdf");
    }
    if host.ends_with("frontiersin.org") {
        return url.contains("/pdf");
    }
    if host.ends_with("biorxiv.org") || host.ends_with("medrxiv.org") {
        return url.contains(".full.pdf");
    }

    false
}

fn is_doi_resolver(host: &str, url: &str) -> bool {
    host == "doi.org"
        || host == "dx.doi.org"
        || url.starts_with("https://doi.org/")
        || url.starts_with("http://doi.org/")
        || url.starts_with("https://dx.doi.org/")
        || url.starts_with("http://dx.doi.org/")
}

fn url_path_and_query(url: &str) -> Option<&str> {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    let path_start = without_scheme.find('/')?;
    Some(&without_scheme[path_start..])
}

fn host_from_url(url: &str) -> String {
    let without_scheme = url.split_once("://").map(|(_, rest)| rest).unwrap_or(url);
    without_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .to_string()
}

fn strip_query_and_fragment(url: &str) -> &str {
    url.split(['?', '#']).next().unwrap_or(url)
}

fn normalize_pmc_id(raw_pmc_id: &str) -> Option<String> {
    let trimmed = raw_pmc_id.trim();
    if trimmed.is_empty() {
        return None;
    }

    let upper = trimmed.to_ascii_uppercase();
    if let Some(digits) = upper.strip_prefix("PMC") {
        if !digits.is_empty() && digits.bytes().all(|byte| byte.is_ascii_digit()) {
            return Some(format!("PMC{digits}"));
        }
        return None;
    }

    if trimmed.bytes().all(|byte| byte.is_ascii_digit()) {
        return Some(format!("PMC{trimmed}"));
    }

    None
}

fn query_param<'a>(url: &'a str, name: &str) -> Option<&'a str> {
    let query = url.split_once('?')?.1.split('#').next().unwrap_or_default();
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        if key == name {
            Some(value)
        } else {
            None
        }
    })
}
