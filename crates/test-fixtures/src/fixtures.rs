use serde::Deserialize;

pub const DOI_SUCCESS: &str = "10.1038/s41586-023-06226-x";
pub const DOI_NO_OA: &str = "10.1145/3613904.3642596";
pub const DOI_DUPLICATE: &str = "10.1038/s41586-023-06226-x";
pub const DOI_FORBIDDEN: &str = "10.9999/forbidden.pdf";
pub const DOI_FAKE_PDF: &str = "10.9999/fake.pdf";
pub const DOI_INTERRUPTED: &str = "10.9999/interrupted.pdf";

pub const REGRESSION_DOI_COMPLETED: &str = "10.1371/journal.pone.0000308";
pub const REGRESSION_DOI_RETRYABLE_FAILURE: &str = "10.1145/3613904.3642596";
pub const REGRESSION_DOI_METADATA_NOT_FOUND: &str = "10.48550/arXiv.1909.12754";

pub const URL_SUCCESS: &str = "https://fixtures.paperdesk.test/success.pdf";
pub const URL_FORBIDDEN: &str = "https://fixtures.paperdesk.test/forbidden.pdf";
pub const URL_FAKE_PDF: &str = "https://fixtures.paperdesk.test/fake.html";
pub const URL_INTERRUPTED: &str = "https://fixtures.paperdesk.test/interrupted.pdf";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RegressionDoiManifest {
    pub manifest_version: u32,
    pub cases: Vec<RegressionDoiCase>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RegressionDoiCase {
    pub doi: String,
    pub scenario_tag: String,
    pub expected: String,
    pub assertions: RegressionDoiAssertions,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct RegressionDoiAssertions {
    pub state: Option<String>,
    pub failure_stage: Option<String>,
    pub failure_code: Option<String>,
    pub retryable: Option<bool>,
    pub retry_count: Option<u8>,
    pub provider_attempts_min_count: Option<u32>,
}

pub fn load_regression_doi_manifest() -> RegressionDoiManifest {
    serde_json::from_str(include_str!("../fixtures/regression-doi-manifest.json"))
        .expect("regression DOI manifest should stay valid JSON")
}
