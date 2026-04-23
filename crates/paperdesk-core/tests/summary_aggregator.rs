use paperdesk_core::summary::SummaryAggregator;
use paperdesk_core::{ItemState, TaskItemRecord, TaskStatus};

fn make_item(seq_no: u32, state: ItemState) -> TaskItemRecord {
    TaskItemRecord {
        item_id: format!("item_{seq_no:03}"),
        task_id: "task_001".to_string(),
        seq_no,
        raw_input: format!("raw-{seq_no}"),
        normalized_doi: format!("10.1000/{seq_no}"),
        source_row_index: seq_no,
        state,
        retryable: false,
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

#[test]
fn summary_counts_terminal_states_correctly() {
    let items = vec![
        make_item(1, ItemState::Completed),
        make_item(2, ItemState::PartialSuccess),
        make_item(3, ItemState::Failed),
        make_item(4, ItemState::Cancelled),
        make_item(5, ItemState::SkippedDuplicate),
    ];

    let summary = SummaryAggregator::snapshot(&items);
    assert_eq!(summary.total_items, 5);
    assert_eq!(summary.completed_items, 1);
    assert_eq!(summary.partial_success_items, 1);
    assert_eq!(summary.failed_items, 1);
    assert_eq!(summary.cancelled_items, 1);
    assert_eq!(summary.duplicate_items, 1);
    assert_eq!(
        SummaryAggregator::derive_task_status(&items, false),
        TaskStatus::CompletedWithFailures
    );
}
