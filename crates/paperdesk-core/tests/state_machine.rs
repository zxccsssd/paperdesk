use paperdesk_core::state_machine::ItemStateMachine;
use paperdesk_core::{FailureCode, FailureStage, ItemState, TaskItemRecord};

fn item_record() -> TaskItemRecord {
    TaskItemRecord {
        item_id: "item_001".to_string(),
        task_id: "task_001".to_string(),
        seq_no: 1,
        raw_input: "10.1038/s41586-023-06226-x".to_string(),
        normalized_doi: "10.1038/s41586-023-06226-x".to_string(),
        source_row_index: 1,
        state: ItemState::Pending,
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

#[test]
fn retry_duplicate_and_cancel_transitions_are_supported() {
    let mut item = item_record();

    let retry = ItemStateMachine::schedule_retry(
        &mut item,
        FailureStage::OaLookup,
        FailureCode::OaNotFound,
        "retry later",
        "2026-04-22T00:00:05Z".to_string(),
    );
    assert_eq!(retry.current_state, ItemState::RetryScheduled);
    assert_eq!(
        ItemStateMachine::resume_state_for_retry(FailureStage::OaLookup),
        ItemState::SearchingOa
    );

    let duplicate = ItemStateMachine::mark_duplicate(
        &mut item,
        "item_001".to_string(),
        Some("item_001".to_string()),
    );
    assert_eq!(duplicate.current_state, ItemState::SkippedDuplicate);

    let mut cancel_item = item_record();
    let requested = ItemStateMachine::request_cancel(&mut cancel_item, "stop");
    assert_eq!(requested.current_state, ItemState::CancelRequested);
    let cancelled = ItemStateMachine::finalize_cancel(&mut cancel_item, "done");
    assert_eq!(cancelled.current_state, ItemState::Cancelled);
}
