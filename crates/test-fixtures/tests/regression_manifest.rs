use std::collections::HashSet;

use test_fixtures::{
    load_regression_doi_manifest, RegressionDoiCase, REGRESSION_DOI_ARXIV_COMPLETED,
    REGRESSION_DOI_COMPLETED, REGRESSION_DOI_METADATA_NOT_FOUND, REGRESSION_DOI_RETRYABLE_FAILURE,
};

#[test]
fn regression_manifest_loads_four_supported_cases() {
    let manifest = load_regression_doi_manifest();

    assert_eq!(manifest.manifest_version, 1);
    assert_eq!(manifest.cases.len(), 4);

    let unique_dois = manifest
        .cases
        .iter()
        .map(|case| case.doi.as_str())
        .collect::<HashSet<_>>();
    assert_eq!(unique_dois.len(), manifest.cases.len());
}

#[test]
fn regression_manifest_preserves_expected_assertions() {
    let manifest = load_regression_doi_manifest();

    let completed = find_case(&manifest.cases, REGRESSION_DOI_COMPLETED);
    assert_eq!(completed.scenario_tag, "success");
    assert_eq!(completed.expected, "completed");
    assert_eq!(completed.assertions.state.as_deref(), Some("completed"));
    assert_eq!(completed.assertions.failure_stage, None);
    assert_eq!(completed.assertions.failure_code, None);

    let retryable_failure = find_case(&manifest.cases, REGRESSION_DOI_RETRYABLE_FAILURE);
    assert_eq!(
        retryable_failure.scenario_tag,
        "permission_restricted_retryable_failure"
    );
    assert_eq!(retryable_failure.expected, "retryable_failure");
    assert_eq!(
        retryable_failure.assertions.failure_stage.as_deref(),
        Some("pdf_download")
    );
    assert_eq!(
        retryable_failure.assertions.failure_code.as_deref(),
        Some("pdf_forbidden")
    );
    assert_eq!(retryable_failure.assertions.retryable, Some(true));

    let arxiv_completed = find_case(&manifest.cases, REGRESSION_DOI_ARXIV_COMPLETED);
    assert_eq!(arxiv_completed.scenario_tag, "arxiv_success");
    assert_eq!(arxiv_completed.expected, "completed");
    assert_eq!(
        arxiv_completed.assertions.state.as_deref(),
        Some("completed")
    );
    assert_eq!(arxiv_completed.assertions.failure_stage, None);
    assert_eq!(arxiv_completed.assertions.failure_code, None);
    assert_eq!(
        arxiv_completed.assertions.provider_attempts_min_count,
        Some(5)
    );
    assert_eq!(
        arxiv_completed
            .assertions
            .metadata_json
            .as_ref()
            .and_then(|assertions| assertions.source_provider.as_deref()),
        Some("arxiv")
    );
    assert_eq!(
        arxiv_completed
            .assertions
            .source_json
            .as_ref()
            .and_then(|assertions| assertions.metadata_source_provider.as_deref()),
        Some("arxiv")
    );
    assert_eq!(
        arxiv_completed
            .assertions
            .source_json
            .as_ref()
            .and_then(|assertions| assertions.metadata_source_arxiv_id.as_deref()),
        Some("1909.12754")
    );
    assert_eq!(
        arxiv_completed
            .assertions
            .source_json
            .as_ref()
            .and_then(|assertions| assertions.oa_candidates_first_source_provider.as_deref()),
        Some("arxiv")
    );
    assert_eq!(
        arxiv_completed
            .assertions
            .source_json
            .as_ref()
            .and_then(|assertions| assertions.selected_oa_url.as_deref()),
        Some("https://arxiv.org/pdf/1909.12754")
    );
    assert_eq!(
        arxiv_completed
            .assertions
            .files
            .as_ref()
            .and_then(|assertions| assertions.paper_pdf_exists),
        Some(true)
    );

    let metadata_not_found = find_case(&manifest.cases, REGRESSION_DOI_METADATA_NOT_FOUND);
    assert_eq!(metadata_not_found.scenario_tag, "metadata_terminal_failure");
    assert_eq!(metadata_not_found.expected, "failed_metadata_not_found");
    assert_eq!(
        metadata_not_found.assertions.state.as_deref(),
        Some("failed")
    );
    assert_eq!(
        metadata_not_found.assertions.failure_stage.as_deref(),
        Some("metadata_resolution")
    );
    assert_eq!(
        metadata_not_found.assertions.failure_code.as_deref(),
        Some("metadata_not_found")
    );
    assert_eq!(metadata_not_found.assertions.retry_count, Some(0));
    assert_eq!(
        metadata_not_found.assertions.provider_attempts_min_count,
        Some(2)
    );
}

fn find_case<'a>(cases: &'a [RegressionDoiCase], doi: &str) -> &'a RegressionDoiCase {
    cases
        .iter()
        .find(|case| case.doi == doi)
        .unwrap_or_else(|| panic!("expected regression case for DOI `{doi}` to exist"))
}
