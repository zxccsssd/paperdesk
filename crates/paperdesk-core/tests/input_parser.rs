use paperdesk_core::input_parser::InputParser;
use paperdesk_core::{
    CreateTaskPayload, CreateTaskRuntimeConfigOverride, FailureCode, FailureStage,
};

fn make_payload(input_source_type: &str, raw_input_lines: Vec<&str>) -> CreateTaskPayload {
    CreateTaskPayload {
        display_name: "parser-test".to_string(),
        input_source_type: input_source_type.to_string(),
        raw_input_lines: raw_input_lines
            .into_iter()
            .map(|line| line.to_string())
            .collect(),
        import_file_name: None,
        runtime_config_override: Some(CreateTaskRuntimeConfigOverride {
            metadata_concurrency: Some(4),
            download_concurrency: Some(2),
            metadata_timeout_secs: Some(15),
            download_timeout_secs: Some(90),
            retry_limit: Some(1),
        }),
    }
}

#[test]
fn parser_accepts_valid_multiline_doi_input() {
    let parser = InputParser;
    let parsed = parser
        .parse(&make_payload(
            "multiline_text",
            vec!["https://doi.org/10.1038/S41586-023-06226-X"],
        ))
        .expect("valid DOI should parse");

    assert_eq!(parsed.items.len(), 1);
    assert_eq!(parsed.items[0].normalized_doi, "10.1038/s41586-023-06226-x");
}

#[test]
fn parser_rejects_invalid_doi() {
    let parser = InputParser;
    let error = parser
        .parse(&make_payload("multiline_text", vec!["not-a-doi"]))
        .expect_err("invalid DOI should fail");

    assert_eq!(error.code, FailureCode::InvalidDoi);
    assert_eq!(error.stage, FailureStage::InputParsing);
}

#[test]
fn parser_rejects_csv_without_doi_column() {
    let parser = InputParser;
    let error = parser
        .parse(&make_payload("csv", vec!["title,year", "paper,2026"]))
        .expect_err("missing doi column should fail");

    assert_eq!(error.code, FailureCode::InvalidInputFormat);
    assert_eq!(error.stage, FailureStage::InputParsing);
}

#[test]
fn parser_normalizes_arxiv_doi_case_and_preserves_supported_version_suffix() {
    let parser = InputParser;
    let parsed = parser
        .parse(&make_payload(
            "multiline_text",
            vec![
                "10.48550/arXiv.1909.12754",
                "https://doi.org/10.48550/arXiv.1909.12754v2",
            ],
        ))
        .expect("supported arXiv DOI forms should normalize cleanly");

    assert_eq!(parsed.items.len(), 2);
    assert_eq!(parsed.items[0].normalized_doi, "10.48550/arxiv.1909.12754");
    assert_eq!(
        parsed.items[1].normalized_doi,
        "10.48550/arxiv.1909.12754v2"
    );
}
