use crate::state_machine::ItemStateMachine;
use crate::storage::export::MirrorExporter;
use crate::storage::json_mirror::JsonMirrorWriter;
use crate::storage::paths::TaskPaths;
use crate::storage::pdf_file::PdfFileManager;
use crate::storage::repository::{
    PersistedTaskBundle, TaskBundleRepository, MIRROR_STATE_PENDING_REPAIR, MIRROR_STATE_READY,
};
use crate::summary::SummaryAggregator;
use crate::{ContractError, FailureCode, FailureStage, ItemState, TaskItemRecord, TaskStatus};
use serde_json::{json, Value};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ItemArtifactBundle {
    pub seq_no: u32,
    pub metadata_json: Value,
    pub source_json: Value,
    pub pdf_bytes: Option<Vec<u8>>,
    pub staged_pdf_path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct TaskWriteBundle {
    pub snapshot: PersistedTaskBundle,
    pub task_json: Value,
    pub summary_json: Value,
    pub item_artifacts: Vec<ItemArtifactBundle>,
}

impl TaskWriteBundle {
    pub fn from_snapshot(snapshot: PersistedTaskBundle) -> Self {
        let item_artifacts = snapshot
            .items
            .iter()
            .map(|item| ItemArtifactBundle {
                seq_no: item.seq_no,
                metadata_json: json!({
                    "item_id": item.item_id,
                    "normalized_doi": item.normalized_doi,
                    "state": item.state,
                    "canonical_item_id": item.canonical_item_id,
                    "metadata_path": item.metadata_path,
                }),
                source_json: json!({
                    "item_id": item.item_id,
                    "task_id": item.task_id,
                    "state": item.state,
                    "failure_stage": item.failure_stage,
                    "failure_code": item.failure_code,
                    "failure_message": item.failure_message,
                    "retry_count": item.retry_count,
                }),
                pdf_bytes: None,
                staged_pdf_path: None,
            })
            .collect::<Vec<_>>();

        Self {
            task_json: serde_json::to_value(&snapshot.task).unwrap_or_else(|_| json!({})),
            summary_json: serde_json::to_value(&snapshot.task.summary_snapshot)
                .unwrap_or_else(|_| json!({})),
            snapshot,
            item_artifacts,
        }
    }

    pub fn with_item_pdf_bytes(mut self, seq_no: u32, pdf_bytes: Vec<u8>) -> Self {
        if let Some(item) = self
            .item_artifacts
            .iter_mut()
            .find(|item| item.seq_no == seq_no)
        {
            item.pdf_bytes = Some(pdf_bytes);
        }
        self
    }

    pub fn with_item_staged_pdf_path(
        mut self,
        seq_no: u32,
        staged_pdf_path: impl Into<String>,
    ) -> Self {
        if let Some(item) = self
            .item_artifacts
            .iter_mut()
            .find(|item| item.seq_no == seq_no)
        {
            item.staged_pdf_path = Some(staged_pdf_path.into());
        }
        self
    }

    pub fn with_item_metadata_json(mut self, seq_no: u32, metadata_json: Value) -> Self {
        if let Some(item) = self
            .item_artifacts
            .iter_mut()
            .find(|item| item.seq_no == seq_no)
        {
            merge_json_value(&mut item.metadata_json, &metadata_json);
        }
        self
    }

    pub fn with_item_source_json(mut self, seq_no: u32, source_json: Value) -> Self {
        if let Some(item) = self
            .item_artifacts
            .iter_mut()
            .find(|item| item.seq_no == seq_no)
        {
            merge_json_value(&mut item.source_json, &source_json);
        }
        self
    }
}

#[derive(Debug, Clone, Copy)]
enum MirrorFailureTarget {
    TaskJson,
    SummaryJson,
    Metadata(u32),
    Source(u32),
    Pdf(u32),
    EventsLog,
    FailuresCsv,
}

pub struct FixedDualWriteCoordinator<R> {
    repository: R,
    json_writer: JsonMirrorWriter,
    pdf_manager: PdfFileManager,
    exporter: MirrorExporter,
}

impl<R> FixedDualWriteCoordinator<R>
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

    pub fn persist(
        &self,
        tasks_root: &Path,
        bundle: &TaskWriteBundle,
    ) -> Result<(), ContractError> {
        let task_paths = TaskPaths::new(tasks_root, bundle.snapshot.task.task_id.clone());

        let mut pending_bundle = bundle.snapshot.clone();
        pending_bundle.mirror_state = MIRROR_STATE_PENDING_REPAIR.to_string();
        self.repository.save_task_bundle(&pending_bundle)?;

        let file_write_result = self.write_files(&task_paths, bundle);
        if let Err((target, error)) = file_write_result {
            let _ = self.pdf_manager.cleanup_incomplete(&task_paths.task_dir());
            let downgraded = downgrade_bundle(&bundle.snapshot, target);
            self.repository.save_task_bundle(&downgraded)?;
            return Err(error);
        }

        let mut ready_bundle = bundle.snapshot.clone();
        ready_bundle.mirror_state = MIRROR_STATE_READY.to_string();
        self.repository.save_task_bundle(&ready_bundle)?;
        Ok(())
    }

    fn write_files(
        &self,
        task_paths: &TaskPaths,
        bundle: &TaskWriteBundle,
    ) -> Result<(), (MirrorFailureTarget, ContractError)> {
        self.json_writer
            .write_json_value(&task_paths.task_json(), &bundle.task_json)
            .map_err(|error| (MirrorFailureTarget::TaskJson, error))?;

        for item in &bundle.item_artifacts {
            let item_paths = task_paths.item(item.seq_no);
            self.json_writer
                .write_json_value(&item_paths.metadata_json(), &item.metadata_json)
                .map_err(|error| (MirrorFailureTarget::Metadata(item.seq_no), error))?;
            self.json_writer
                .write_json_value(&item_paths.source_json(), &item.source_json)
                .map_err(|error| (MirrorFailureTarget::Source(item.seq_no), error))?;
            if let Some(staged_pdf_path) = &item.staged_pdf_path {
                self.pdf_manager
                    .commit_staged_pdf(Path::new(staged_pdf_path), &item_paths.pdf())
                    .map_err(|error| (MirrorFailureTarget::Pdf(item.seq_no), error))?;
            } else if let Some(pdf_bytes) = &item.pdf_bytes {
                self.pdf_manager
                    .write_pdf_atomically(&item_paths.pdf(), pdf_bytes)
                    .map_err(|error| (MirrorFailureTarget::Pdf(item.seq_no), error))?;
            }
        }

        self.json_writer
            .write_json_value(&task_paths.summary_json(), &bundle.summary_json)
            .map_err(|error| (MirrorFailureTarget::SummaryJson, error))?;
        self.exporter
            .write_events_log(task_paths, &bundle.snapshot.events)
            .map_err(|error| (MirrorFailureTarget::EventsLog, error))?;
        self.exporter
            .write_failures_csv(task_paths, &bundle.snapshot.items)
            .map_err(|error| (MirrorFailureTarget::FailuresCsv, error))?;

        Ok(())
    }
}

fn downgrade_bundle(
    bundle: &PersistedTaskBundle,
    target: MirrorFailureTarget,
) -> PersistedTaskBundle {
    let mut downgraded = bundle.clone();
    let affected_seq = match target {
        MirrorFailureTarget::Metadata(seq)
        | MirrorFailureTarget::Source(seq)
        | MirrorFailureTarget::Pdf(seq) => Some(seq),
        MirrorFailureTarget::TaskJson
        | MirrorFailureTarget::SummaryJson
        | MirrorFailureTarget::EventsLog
        | MirrorFailureTarget::FailuresCsv => None,
    };

    let (fallback_state, failure_code, failure_message) = match target {
        MirrorFailureTarget::Pdf(_) => (
            ItemState::DownloadingPdf,
            FailureCode::MirrorWriteFailed,
            "pdf mirror write failed; item returned to downloading_pdf",
        ),
        _ => (
            ItemState::Deduplicating,
            FailureCode::MirrorWriteFailed,
            "json/export mirror write failed; item returned to deduplicating",
        ),
    };

    for item in &mut downgraded.items {
        if affected_seq.map(|seq| seq != item.seq_no).unwrap_or(false) {
            continue;
        }
        if matches!(
            item.state,
            ItemState::Completed | ItemState::PartialSuccess | ItemState::SkippedDuplicate
        ) {
            let _ = ItemStateMachine::transition(
                item,
                fallback_state,
                Some(failure_message.to_string()),
            );
            item.failure_stage = Some(FailureStage::StorageMirror);
            item.failure_code = Some(failure_code);
            item.failure_message = Some(failure_message.to_string());
            if matches!(fallback_state, ItemState::DownloadingPdf) {
                item.pdf_path = None;
            }
        }
    }

    downgraded.task.summary_snapshot = SummaryAggregator::snapshot(&downgraded.items);
    downgraded.task.status = derive_non_terminal_task_status(&downgraded.items);
    downgraded.mirror_state = MIRROR_STATE_PENDING_REPAIR.to_string();
    downgraded
}

fn derive_non_terminal_task_status(items: &[TaskItemRecord]) -> TaskStatus {
    if items.iter().any(|item| {
        matches!(
            item.state,
            ItemState::Pending
                | ItemState::ResolvingMetadata
                | ItemState::SearchingOa
                | ItemState::DownloadingPdf
                | ItemState::Deduplicating
                | ItemState::RetryScheduled
                | ItemState::CancelRequested
        )
    }) {
        TaskStatus::Queued
    } else {
        SummaryAggregator::derive_task_status(items, false)
    }
}

fn merge_json_value(target: &mut Value, extra: &Value) {
    if let (Some(target_map), Some(extra_map)) = (target.as_object_mut(), extra.as_object()) {
        for (key, value) in extra_map {
            target_map.insert(key.clone(), value.clone());
        }
    } else {
        *target = extra.clone();
    }
}
