use provider_http::common::{extract_arxiv_id_from_doi, is_supported_arxiv_doi};

#[test]
fn supported_arxiv_dois_are_recognized_and_extract_ids() {
    let cases = [
        ("10.48550/arxiv.1909.12754", "1909.12754"),
        ("10.48550/arxiv.1909.12754v2", "1909.12754v2"),
        ("10.48550/arxiv.0706.0001", "0706.0001"),
        ("10.48550/arxiv.1501.00001v3", "1501.00001v3"),
    ];

    for (doi, expected_id) in cases {
        assert!(
            is_supported_arxiv_doi(doi),
            "expected `{doi}` to be recognized as a supported arXiv DOI"
        );
        assert_eq!(extract_arxiv_id_from_doi(doi).as_deref(), Some(expected_id));
    }
}

#[test]
fn unsupported_arxiv_doi_shapes_are_rejected() {
    let cases = [
        "10.1038/s41586-023-06226-x",
        "10.48550/arxiv.hep-th/9901001",
        "10.48550/arxiv.1909.127",
        "10.48550/arxiv.1909.127546",
        "10.48550/arxiv.1909.12754v",
        "10.48550/arxiv.1909.12754v2.1",
        "10.48550/arxiv.1909.12a54",
        "10.48550/arxiv.1909.12754vv2",
    ];

    for doi in cases {
        assert!(
            !is_supported_arxiv_doi(doi),
            "expected `{doi}` to be rejected by the arXiv DOI matcher"
        );
        assert_eq!(extract_arxiv_id_from_doi(doi), None);
    }
}
