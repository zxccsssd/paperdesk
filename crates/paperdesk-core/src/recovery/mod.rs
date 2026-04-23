use crate::event_bus::TASK_RECOVERY_DETECTED_EVENT_NAME;
use crate::storage::export::MirrorExporter;
use crate::storage::json_mirror::JsonMirrorWriter;
use crate::storage::paths::TaskPaths;
use crate::storage::pdf_file::PdfFileManager;
use crate::storage::repository::{
    PersistedTaskBundle, TaskBundleRepository, TaskEventEnvelope, MIRROR_STATE_PENDING_REPAIR,
    MIRROR_STATE_READY,
};
use crate::summary::SummaryAggregator;
use crate::{ContractError, ItemState, TaskRecoveryDetectedEvent, TaskStatus};
use serde_json::json;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct RecoveryOutcome {
    pub bundle: PersistedTaskBundle,
    pub cleaned_paths: Vec<PathBuf>,
    pub recovery_event: TaskRecoveryDetectedEvent,
}

pub struct RecoveryScanner<R> {
    repository: R,
    json_writer: JsonMirrorWriter,
    pdf_manager: PdfFileManager,
    exporter: MirrorExporter,
}

impl<R> RecoveryScanner<R>
where
    R: TaskBundleRepository,
{
    pub fn new(repository: R) -> Self {
        Self {
            repository,
            json_writer: JsonMirrorWriter,
            pdf_manager: PdfFileManager,
            exporter: MirrorExporter,
        }
    }

    pub fn recover_task(
        &self,
        task_id: &str,
        tasks_root: &Path,
        occurred_at: &str,
    ) -> Result<RecoveryOutcome, ContractError> {
        let Some(mut bundle) = self.repository.load_task_bundle(task_id)? else {
            return Err(ContractError::new(
                crate::FailureCode::InternalError,
                crate::FailureStage::Recovery,
                format!("task `{task_id}` not found for recovery"),
            ));
        };

        let task_paths = TaskPaths::new(tasks_root, bundle.task.task_id.clone());
        let cleaned_paths = self
            .pdf_manager
            .cleanup_incomplete(&task_paths.task_dir())?;
        let recovered_states = normalize_recovery_states(&mut bundle, &task_paths);

        let recovery_event = TaskRecoveryDetectedEvent {
            task_id: bundle.task.task_id.clone(),
            recovered_states: recovered_states.iter().copied().collect(),
            occurred_at: occurred_at.to_string(),
            message: format!(
                "recovery cleaned {} incomplete file(s)",
                cleaned_paths.len()
            ),
        };
        bundle.events.push(TaskEventEnvelope {
            task_id: bundle.task.task_id.clone(),
            item_id: None,
            event_name: TASK_RECOVERY_DETECTED_EVENT_NAME.to_string(),
            payload_json: serde_json::to_string(&recovery_event).map_err(|error| {
                ContractError::new(
                    crate::FailureCode::InternalError,
                    crate::FailureStage::Recovery,
                    format!("failed to serialize recovery event: {error}"),
                )
            })?,
            occurred_at: occurred_at.to_string(),
        });
        bundle.mirror_state = MIRROR_STATE_PENDING_REPAIR.to_string();
        self.repository.save_task_bundle(&bundle)?;

        self.rewrite_mirrors(&task_paths, &bundle)?;

        bundle.mirror_state = MIRROR_STATE_READY.to_string();
        self.repository.save_task_bundle(&bundle)?;

        Ok(RecoveryOutcome {
            bundle,
            cleaned_paths,
            recovery_event,
        })
    }

    fn rewrite_mirrors(
        &self,
        task_paths: &TaskPaths,
        bundle: &PersistedTaskBundle,
    ) -> Result<(), ContractError> {
        self.json_writer
            .write_json(&task_paths.task_json(), &bundle.task)?;
        self.json_writer
            .write_json(&task_paths.summary_json(), &bundle.task.summary_snapshot)?;

        for item in &bundle.items {
            let item_paths = task_paths.item(item.seq_no);
            self.json_writer.write_json_value(
                &item_paths.metadata_json(),
                &json!({
                    "item_id": item.item_id,
                    "normalized_doi": item.normalized_doi,
                    "state": item.state,
                    "canonical_item_id": item.canonical_item_id,
                    "metadata_path": item.metadata_path,
                }),
            )?;
            self.json_writer.write_json_value(
                &item_paths.source_json(),
                &json!({
                    "item_id": item.item_id,
                    "task_id": item.task_id,
                    "state": item.state,
                    "failure_stage": item.failure_stage,
                    "failure_code": item.failure_code,
                    "failure_message": item.failure_message,
                    "retry_count": item.retry_count,
                }),
            )?;
        }

        self.exporter.write_events_log(task_paths, &bundle.events)?;
        self.exporter
            .write_failures_csv(task_paths, &bundle.items)?;
        Ok(())
    }
}

fn normalize_recovery_states(
    bundle: &mut PersistedTaskBundle,
    task_paths: &TaskPaths,
) -> Vec<ItemState> {
    let mut recovered_states = Vec::new();

    for item in &mut bundle.items {
        match item.state {
            ItemState::CancelRequested => {
                item.state = ItemState::Cancelled;
                item.retryable = false;
                item.next_retry_at = None;
                push_unique_state(&mut recovered_states, ItemState::CancelRequested);
                push_unique_state(&mut recovered_states, ItemState::Cancelled);
            }
            ItemState::Completed | ItemState::PartialSuccess => {
                let pdf_exists = item
                    .pdf_path
                    .as_ref()
                    .map(|path| task_paths.task_dir().join(path).exists())
                    .unwrap_or(false);
                if item.pdf_path.is_some() && !pdf_exists {
                    item.state = ItemState::DownloadingPdf;
                    item.pdf_path = None;
                    push_unique_state(&mut recovered_states, ItemState::DownloadingPdf);
                }
            }
            ItemState::RetryScheduled => {
                push_unique_state(&mut recovered_states, ItemState::RetryScheduled);
            }
            ItemState::ResolvingMetadata
            | ItemState::SearchingOa
            | ItemState::DownloadingPdf
            | ItemState::Deduplicating => {
                push_unique_state(&mut recovered_states, item.state);
            }
            _ => {}
        }
    }

    bundle.task.summary_snapshot = SummaryAggregator::snapshot(&bundle.items);
    bundle.task.status = if bundle.items.iter().any(|item| {
        matches!(
            item.state,
            ItemState::Pending
                | ItemState::ResolvingMetadata
                | ItemState::SearchingOa
                | ItemState::DownloadingPdf
                | ItemState::Deduplicating
                | ItemState::RetryScheduled
        )
    }) {
        TaskStatus::Queued
    } else {
        SummaryAggregator::derive_task_status(&bundle.items, false)
    };

    recovered_states
}

fn push_unique_state(states: &mut Vec<ItemState>, state: ItemState) {
    if !states.contains(&state) {
        states.push(state);
    }
}
