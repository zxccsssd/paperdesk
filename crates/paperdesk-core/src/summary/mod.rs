use crate::{ItemState, TaskItemRecord, TaskStatus, TaskSummarySnapshot};

pub struct SummaryAggregator;

impl SummaryAggregator {
    pub fn snapshot(items: &[TaskItemRecord]) -> TaskSummarySnapshot {
        let mut summary = TaskSummarySnapshot {
            total_items: items.len() as u32,
            completed_items: 0,
            partial_success_items: 0,
            failed_items: 0,
            cancelled_items: 0,
            duplicate_items: 0,
        };

        for item in items {
            match item.state {
                ItemState::Completed => summary.completed_items += 1,
                ItemState::PartialSuccess => summary.partial_success_items += 1,
                ItemState::Failed => summary.failed_items += 1,
                ItemState::Cancelled => summary.cancelled_items += 1,
                ItemState::SkippedDuplicate => summary.duplicate_items += 1,
                _ => {}
            }
        }

        summary
    }

    pub fn derive_task_status(items: &[TaskItemRecord], stop_requested: bool) -> TaskStatus {
        if items.is_empty() {
            return TaskStatus::Draft;
        }

        if items.iter().any(|item| {
            matches!(
                item.state,
                ItemState::ResolvingMetadata
                    | ItemState::SearchingOa
                    | ItemState::DownloadingPdf
                    | ItemState::Deduplicating
            )
        }) {
            return if stop_requested {
                TaskStatus::Stopping
            } else {
                TaskStatus::Running
            };
        }

        if items
            .iter()
            .any(|item| matches!(item.state, ItemState::Pending | ItemState::RetryScheduled))
        {
            return if stop_requested {
                TaskStatus::Stopping
            } else {
                TaskStatus::Queued
            };
        }

        if stop_requested && items.iter().any(|item| item.state == ItemState::Cancelled) {
            return TaskStatus::Cancelled;
        }

        let summary = Self::snapshot(items);
        if summary.partial_success_items > 0
            || summary.failed_items > 0
            || summary.cancelled_items > 0
        {
            TaskStatus::CompletedWithFailures
        } else {
            TaskStatus::Completed
        }
    }
}
