use crate::{FailureCode, FailureStage, ItemState, TaskItemRecord, TaskItemStateChangedEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StateTransition {
    pub previous_state: ItemState,
    pub current_state: ItemState,
    pub message: Option<String>,
}

pub struct ItemStateMachine;

impl ItemStateMachine {
    pub fn transition(
        item: &mut TaskItemRecord,
        next_state: ItemState,
        message: Option<String>,
    ) -> StateTransition {
        let previous_state = item.state;
        item.state = next_state;
        StateTransition {
            previous_state,
            current_state: next_state,
            message,
        }
    }

    pub fn can_schedule_retry(item: &TaskItemRecord, retry_limit: u8, task_stopping: bool) -> bool {
        !task_stopping
            && item.retry_count < retry_limit
            && !matches!(
                item.state,
                ItemState::Cancelled
                    | ItemState::Completed
                    | ItemState::PartialSuccess
                    | ItemState::Failed
                    | ItemState::SkippedDuplicate
            )
    }

    pub fn schedule_retry(
        item: &mut TaskItemRecord,
        stage: FailureStage,
        code: FailureCode,
        message: impl Into<String>,
        next_retry_at: String,
    ) -> StateTransition {
        item.retry_count = item.retry_count.saturating_add(1);
        item.retryable = true;
        item.next_retry_at = Some(next_retry_at);
        item.failure_stage = Some(stage);
        item.failure_code = Some(code);
        item.failure_message = Some(message.into());

        Self::transition(
            item,
            ItemState::RetryScheduled,
            item.failure_message.clone(),
        )
    }

    pub fn mark_duplicate(
        item: &mut TaskItemRecord,
        canonical_item_id: String,
        duplicate_of: Option<String>,
    ) -> StateTransition {
        item.retryable = false;
        item.next_retry_at = None;
        item.canonical_item_id = Some(canonical_item_id.clone());
        item.duplicate_of = duplicate_of.or(Some(canonical_item_id));
        Self::transition(
            item,
            ItemState::SkippedDuplicate,
            Some("duplicate item detected; reuse canonical artifact".to_string()),
        )
    }

    pub fn request_cancel(
        item: &mut TaskItemRecord,
        message: impl Into<String>,
    ) -> StateTransition {
        Self::transition(item, ItemState::CancelRequested, Some(message.into()))
    }

    pub fn finalize_cancel(
        item: &mut TaskItemRecord,
        message: impl Into<String>,
    ) -> StateTransition {
        item.retryable = false;
        item.next_retry_at = None;
        Self::transition(item, ItemState::Cancelled, Some(message.into()))
    }

    pub fn mark_partial_success(
        item: &mut TaskItemRecord,
        stage: FailureStage,
        code: FailureCode,
        message: impl Into<String>,
        retryable: bool,
    ) -> StateTransition {
        item.retryable = retryable;
        item.failure_stage = Some(stage);
        item.failure_code = Some(code);
        item.failure_message = Some(message.into());
        Self::transition(
            item,
            ItemState::PartialSuccess,
            item.failure_message.clone(),
        )
    }

    pub fn mark_failed(
        item: &mut TaskItemRecord,
        stage: FailureStage,
        code: FailureCode,
        message: impl Into<String>,
        retryable: bool,
    ) -> StateTransition {
        item.retryable = retryable;
        item.next_retry_at = None;
        item.failure_stage = Some(stage);
        item.failure_code = Some(code);
        item.failure_message = Some(message.into());
        Self::transition(item, ItemState::Failed, item.failure_message.clone())
    }

    pub fn mark_completed(
        item: &mut TaskItemRecord,
        canonical_item_id: Option<String>,
    ) -> StateTransition {
        item.retryable = false;
        item.next_retry_at = None;
        item.failure_stage = None;
        item.failure_code = None;
        item.failure_message = None;
        item.canonical_item_id = canonical_item_id;
        Self::transition(
            item,
            ItemState::Completed,
            Some("item completed successfully".to_string()),
        )
    }

    pub fn resume_state_for_retry(stage: FailureStage) -> ItemState {
        match stage {
            FailureStage::InputParsing => ItemState::Pending,
            FailureStage::MetadataResolution => ItemState::ResolvingMetadata,
            FailureStage::OaLookup => ItemState::SearchingOa,
            FailureStage::PdfDownload => ItemState::DownloadingPdf,
            FailureStage::Deduplication => ItemState::Deduplicating,
            FailureStage::StorageMirror | FailureStage::Recovery | FailureStage::Unknown => {
                ItemState::Pending
            }
        }
    }

    pub fn build_event(
        task_id: &str,
        item: &TaskItemRecord,
        occurred_at: String,
        transition: &StateTransition,
    ) -> TaskItemStateChangedEvent {
        TaskItemStateChangedEvent {
            task_id: task_id.to_string(),
            item_id: item.item_id.clone(),
            seq_no: item.seq_no,
            previous_state: transition.previous_state,
            current_state: transition.current_state,
            occurred_at,
            message: transition.message.clone(),
        }
    }
}
