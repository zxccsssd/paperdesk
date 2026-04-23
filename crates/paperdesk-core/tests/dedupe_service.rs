use paperdesk_core::dedupe_service::TaskLocalDedupeService;
use paperdesk_core::{DownloadResult, ItemState, ResolvedMetadata, TaskItemRecord};

fn item(item_id: &str, seq_no: u32) -> TaskItemRecord {
    TaskItemRecord {
        item_id: item_id.to_string(),
        task_id: "task".to_string(),
        seq_no,
        raw_input: format!("10.1000/{seq_no}"),
        normalized_doi: format!("10.1000/{seq_no}"),
        source_row_index: seq_no,
        state: ItemState::Deduplicating,
        retryable: true,
        retry_count: 0,
        next_retry_at: None,
        failure_stage: None,
        failure_code: None,
        failure_message: None,
        duplicate_of: None,
        canonical_item_id: None,
        metadata_path: None,
        pdf_path: None,
        source_path: None,
    }
}

fn metadata(doi: &str) -> ResolvedMetadata {
    ResolvedMetadata {
        doi: doi.to_string(),
        title: "Title".to_string(),
        authors: vec!["Alice".to_string()],
        first_author: Some("Alice".to_string()),
        year: Some(2024),
        venue: None,
        publisher: None,
        source_provider: "crossref".to_string(),
        source_confidence: 95,
        completeness_score: 60,
        raw_payload_ref: None,
    }
}

fn download(sha: &str) -> DownloadResult {
    DownloadResult {
        final_url: "https://example.test/paper.pdf".to_string(),
        http_status: 200,
        mime_type: "application/pdf".to_string(),
        file_size: 128,
        sha256: sha.to_string(),
        saved_path: "items\\001\\paper.pdf.part".to_string(),
        validated_as_pdf: true,
        error_code: None,
    }
}

#[test]
fn dedupe_service_prefers_doi_then_sha256() {
    let mut service = TaskLocalDedupeService::default();

    let first = service.decide(
        &item("item_001", 1),
        &metadata("10.1000/demo"),
        &download("aaa"),
        "items\\001\\paper.pdf".to_string(),
    );
    assert!(!first.decision.is_duplicate);

    let duplicate_doi = service.decide(
        &item("item_002", 2),
        &metadata("10.1000/demo"),
        &download("bbb"),
        "items\\002\\paper.pdf".to_string(),
    );
    assert!(duplicate_doi.decision.is_duplicate);
    assert_eq!(duplicate_doi.decision.matched_by.as_deref(), Some("doi"));
    assert_eq!(
        duplicate_doi.canonical_pdf_path.as_deref(),
        Some("items\\001\\paper.pdf")
    );

    let duplicate_sha = service.decide(
        &item("item_003", 3),
        &metadata("10.1000/other"),
        &download("aaa"),
        "items\\003\\paper.pdf".to_string(),
    );
    assert!(duplicate_sha.decision.is_duplicate);
    assert_eq!(duplicate_sha.decision.matched_by.as_deref(), Some("sha256"));
}
