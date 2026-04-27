mod error_normalizer;

use crate::dedupe_service::{DedupeOutcome, TaskLocalDedupeService};
use crate::event_bus::{serialize_event, CoreEvent, EventBusConfig, InMemoryEventBus};
use crate::input_parser::{InputParser, ParsedInputItem};
use crate::pdf_download_service::discard_staged_pdf;
use crate::state_machine::ItemStateMachine;
use crate::storage::paths::{format_item_id, format_item_seq, TaskPaths};
use crate::storage::repository::{PersistedTaskBundle, TaskEventEnvelope, MIRROR_STATE_READY};
use crate::storage::writer::TaskWriteBundle;
use crate::summary::SummaryAggregator;
use crate::{
    ContractError, CreateTaskPayload, DedupeDecision, DownloadFailureDiagnostic, FailureCode,
    FailureStage, GetTaskItemsResponse, ItemState, LogLevel, MetadataQuery, MetadataResolver,
    OACandidate, OALocateQuery, OALocateService, PdfDownloadQuery, PdfDownloadService,
    ProviderAttemptAudit, ResolvedMetadata, TaskDetailResponse, TaskFilter, TaskItemRecord,
    TaskLogEntry, TaskRecord, TaskRuntimeConfig, TaskSummaryUpdatedEvent,
};
use error_normalizer::normalize_download_result;
use serde_json::{json, Value};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

#[derive(Debug, Clone)]
pub struct ExecuteTaskRequest {
    pub task_id: String,
    pub display_name: String,
    pub tasks_root: String,
    pub created_at: String,
    pub updated_at: String,
    pub payload: CreateTaskPayload,
    pub runtime_config: TaskRuntimeConfig,
    pub control: TaskControl,
}

#[derive(Debug, Clone)]
pub struct TaskControl {
    pub stop_after_item_seq: Option<u32>,
    pub now_ms: u64,
    pub retry_delay_ms: u64,
    pub stop_requested: Option<Arc<AtomicBool>>,
}

impl Default for TaskControl {
    fn default() -> Self {
        Self {
            stop_after_item_seq: None,
            now_ms: 0,
            retry_delay_ms: 1_000,
            stop_requested: None,
        }
    }
}

impl TaskControl {
    pub fn is_stop_requested(&self) -> bool {
        self.stop_after_item_seq.is_some()
            || self
                .stop_requested
                .as_ref()
                .map(|signal| signal.load(Ordering::Relaxed))
                .unwrap_or(false)
    }
}

#[derive(Debug, Clone)]
pub struct TaskExecutionReport {
    pub task: TaskRecord,
    pub items: Vec<TaskItemRecord>,
    pub events: Vec<CoreEvent>,
    pub audits: Vec<ProviderAttemptAudit>,
    pub dedupe_decisions: Vec<DedupeDecision>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskExecutionItemArtifact {
    pub item_id: String,
    pub seq_no: u32,
    pub metadata_json: Option<Value>,
    pub source_json: Option<Value>,
    pub staged_pdf_path: Option<String>,
}

impl TaskExecutionItemArtifact {
    fn empty(item_id: String, seq_no: u32) -> Self {
        Self {
            item_id,
            seq_no,
            metadata_json: None,
            source_json: None,
            staged_pdf_path: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TaskExecutionArtifacts {
    pub item_artifacts: Vec<TaskExecutionItemArtifact>,
}

pub struct TaskEngine<M, O, D> {
    parser: InputParser,
    metadata_provider: M,
    oa_locator: O,
    pdf_downloader: D,
    event_bus_config: EventBusConfig,
}

impl<M, O, D> TaskEngine<M, O, D>
where
    M: MetadataResolver,
    O: OALocateService,
    D: PdfDownloadService,
{
    pub fn new(metadata_provider: M, oa_locator: O, pdf_downloader: D) -> Self {
        Self {
            parser: InputParser,
            metadata_provider,
            oa_locator,
            pdf_downloader,
            event_bus_config: EventBusConfig::default(),
        }
    }

    pub fn with_event_bus_config(mut self, config: EventBusConfig) -> Self {
        self.event_bus_config = config;
        self
    }

    pub fn execute(
        &self,
        request: ExecuteTaskRequest,
    ) -> Result<TaskExecutionReport, ContractError> {
        let (report, _) = self.execute_with_artifacts(request)?;
        Ok(report)
    }

    pub fn execute_with_artifacts(
        &self,
        request: ExecuteTaskRequest,
    ) -> Result<(TaskExecutionReport, TaskExecutionArtifacts), ContractError> {
        let parsed = self.parser.parse(&request.payload)?;
        let task_paths = TaskPaths::new(&request.tasks_root, &request.task_id);
        let mut items = parsed
            .items
            .iter()
            .map(|parsed_item| build_task_item(&request, &task_paths, parsed_item))
            .collect::<Vec<_>>();

        let mut event_bus = InMemoryEventBus::new(self.event_bus_config);
        let mut audits = Vec::new();
        let mut dedupe_decisions = Vec::new();
        let mut execution_artifacts = Vec::new();
        let mut dedupe_service = TaskLocalDedupeService::default();
        let stop_requested = request.control.is_stop_requested();

        for index in 0..items.len() {
            let step_offset;
            let execution = {
                let item = &mut items[index];
                step_offset = item.seq_no as u64;

                if request
                    .control
                    .stop_after_item_seq
                    .map(|seq| item.seq_no > seq)
                    .unwrap_or(false)
                    || request.control.is_stop_requested()
                {
                    let requested = ItemStateMachine::request_cancel(
                        item,
                        "task stop requested; item will not start",
                    );
                    event_bus.emit_item_state_changed(ItemStateMachine::build_event(
                        &request.task_id,
                        item,
                        request.updated_at.clone(),
                        &requested,
                    ));
                    let cancelled =
                        ItemStateMachine::finalize_cancel(item, "item cancelled before execution");
                    event_bus.emit_item_state_changed(ItemStateMachine::build_event(
                        &request.task_id,
                        item,
                        request.updated_at.clone(),
                        &cancelled,
                    ));
                    None
                } else {
                    Some(self.process_item(
                        &request,
                        &task_paths,
                        item,
                        &mut dedupe_service,
                        &mut event_bus,
                    ))
                }
            };

            if let Some(execution) = execution {
                audits.extend(execution.audits);
                dedupe_decisions.push(execution.dedupe);
                execution_artifacts.push(execution.artifact);
            }
            self.emit_summary(&request, &items, &mut event_bus, step_offset);
        }

        let summary = SummaryAggregator::snapshot(&items);
        let status = SummaryAggregator::derive_task_status(&items, stop_requested);
        let task = TaskRecord {
            task_id: request.task_id.clone(),
            display_name: request.display_name.clone(),
            status,
            task_dir: task_paths.task_dir().to_string_lossy().into_owned(),
            created_at: request.created_at.clone(),
            updated_at: request.updated_at.clone(),
            runtime_config: request.runtime_config.clone(),
            summary_snapshot: summary,
            recovery_cursor: None,
        };

        Ok((
            TaskExecutionReport {
                task,
                items,
                events: event_bus.into_events(),
                audits,
                dedupe_decisions,
            },
            TaskExecutionArtifacts {
                item_artifacts: execution_artifacts,
            },
        ))
    }

    pub fn get_task_detail(report: &TaskExecutionReport) -> TaskDetailResponse {
        TaskDetailResponse {
            task: report.task.clone(),
            items: report.items.clone(),
        }
    }

    pub fn get_task_items(
        report: &TaskExecutionReport,
        filter: &TaskFilter,
    ) -> GetTaskItemsResponse {
        let items = report
            .items
            .iter()
            .filter(|item| {
                filter.statuses.is_empty() || filter.statuses.contains(&item.state_name())
            })
            .filter(|item| {
                filter
                    .search
                    .as_ref()
                    .map(|search| {
                        item.normalized_doi.contains(search) || item.raw_input.contains(search)
                    })
                    .unwrap_or(true)
            })
            .cloned()
            .collect::<Vec<_>>();

        GetTaskItemsResponse {
            task_id: report.task.task_id.clone(),
            items,
        }
    }

    fn process_item(
        &self,
        request: &ExecuteTaskRequest,
        task_paths: &TaskPaths,
        item: &mut TaskItemRecord,
        dedupe_service: &mut TaskLocalDedupeService,
        event_bus: &mut InMemoryEventBus,
    ) -> ItemExecutionOutcome {
        let mut audits = Vec::new();
        let mut artifact = TaskExecutionItemArtifact::empty(item.item_id.clone(), item.seq_no);

        let resolving = ItemStateMachine::transition(
            item,
            ItemState::ResolvingMetadata,
            Some("metadata resolution started".to_string()),
        );
        event_bus.emit_item_state_changed(ItemStateMachine::build_event(
            &request.task_id,
            item,
            request.updated_at.clone(),
            &resolving,
        ));
        event_bus.append_log(
            &request.task_id,
            build_log_entry(
                "resolve_metadata",
                "metadata resolution started",
                &request.updated_at,
            ),
        );

        let metadata_outcome = match self.metadata_provider.resolve_metadata(MetadataQuery {
            normalized_doi: item.normalized_doi.clone(),
        }) {
            Ok(mut outcome) => {
                audits.extend(patch_audits(
                    std::mem::take(&mut outcome.audits),
                    &request.task_id,
                    &item.item_id,
                    "resolve_metadata",
                ));
                artifact.metadata_json = Some(metadata_json(&outcome.metadata));
                merge_json(
                    &mut artifact.source_json,
                    &json!({ "metadata_source": metadata_source_json(&outcome.metadata) }),
                );
                outcome
            }
            Err(failure) => {
                audits.extend(patch_audits(
                    failure.audits,
                    &request.task_id,
                    &item.item_id,
                    "resolve_metadata",
                ));
                handle_metadata_failure(request, item, event_bus, &failure.error);
                return ItemExecutionOutcome {
                    audits,
                    dedupe: noop_dedupe_decision(),
                    artifact,
                };
            }
        };

        let metadata = metadata_outcome.metadata;
        let searching = ItemStateMachine::transition(
            item,
            ItemState::SearchingOa,
            Some("OA lookup started".to_string()),
        );
        event_bus.emit_item_state_changed(ItemStateMachine::build_event(
            &request.task_id,
            item,
            request.updated_at.clone(),
            &searching,
        ));

        let oa_outcome = match self.oa_locator.locate_oa(OALocateQuery {
            normalized_doi: item.normalized_doi.clone(),
            metadata: metadata.clone(),
        }) {
            Ok(mut outcome) => {
                audits.extend(patch_audits(
                    std::mem::take(&mut outcome.audits),
                    &request.task_id,
                    &item.item_id,
                    "search_oa",
                ));
                outcome
            }
            Err(failure) => {
                audits.extend(patch_audits(
                    failure.audits,
                    &request.task_id,
                    &item.item_id,
                    "search_oa",
                ));
                handle_oa_failure(request, item, event_bus, &failure.error);
                merge_json(&mut artifact.source_json, &source_json(None, None, None));
                return ItemExecutionOutcome {
                    audits,
                    dedupe: noop_dedupe_decision(),
                    artifact,
                };
            }
        };

        if oa_outcome.candidates.is_empty() {
            let transition = if ItemStateMachine::can_schedule_retry(
                item,
                request.runtime_config.retry_limit,
                task_stopping(request),
            ) {
                ItemStateMachine::schedule_retry(
                    item,
                    FailureStage::OaLookup,
                    FailureCode::OaNotFound,
                    "no OA candidate returned",
                    next_retry_at(&request.updated_at, request.control.retry_delay_ms),
                )
            } else {
                ItemStateMachine::mark_partial_success(
                    item,
                    FailureStage::OaLookup,
                    FailureCode::OaNotFound,
                    "no OA candidate returned",
                    true,
                )
            };
            event_bus.emit_item_state_changed(ItemStateMachine::build_event(
                &request.task_id,
                item,
                request.updated_at.clone(),
                &transition,
            ));
            event_bus.append_log(
                &request.task_id,
                build_log_entry("search_oa", "no OA candidate returned", &request.updated_at),
            );
            merge_json(
                &mut artifact.source_json,
                &source_json(Some(&oa_outcome.candidates), None, None),
            );
            return ItemExecutionOutcome {
                audits,
                dedupe: noop_dedupe_decision(),
                artifact,
            };
        }

        merge_json(
            &mut artifact.source_json,
            &source_json(Some(&oa_outcome.candidates), None, None),
        );

        let downloading = ItemStateMachine::transition(
            item,
            ItemState::DownloadingPdf,
            Some(format!(
                "downloading PDF from {} OA candidate(s)",
                oa_outcome.candidates.len()
            )),
        );
        event_bus.emit_item_state_changed(ItemStateMachine::build_event(
            &request.task_id,
            item,
            request.updated_at.clone(),
            &downloading,
        ));

        let mut download_attempts = Vec::new();
        let mut successful_download = None;
        let mut successful_candidate = None;
        let mut download_failures = Vec::new();

        for (candidate_index, candidate) in oa_outcome.candidates.iter().enumerate() {
            let download_outcome = match self.pdf_downloader.download_pdf(PdfDownloadQuery {
                url: candidate.url.clone(),
                temp_path: task_paths
                    .item(item.seq_no)
                    .pdf_part()
                    .to_string_lossy()
                    .into_owned(),
                timeout_secs: request.runtime_config.download_timeout_secs,
            }) {
                Ok(mut outcome) => {
                    audits.extend(patch_audits(
                        std::mem::take(&mut outcome.audits),
                        &request.task_id,
                        &item.item_id,
                        "download_pdf",
                    ));
                    outcome
                }
                Err(failure) => {
                    let download_diagnostic = failure.download_diagnostic.clone();
                    audits.extend(patch_audits(
                        failure.audits,
                        &request.task_id,
                        &item.item_id,
                        "download_pdf",
                    ));
                    let error = failure.error;
                    download_attempts.push(failed_download_attempt_json(
                        candidate_index,
                        candidate,
                        &error,
                        download_diagnostic.as_ref(),
                    ));
                    download_failures.push(DownloadCandidateFailure {
                        error,
                        candidate: candidate.clone(),
                        diagnostic: download_diagnostic,
                    });
                    continue;
                }
            };

            let download_result = download_outcome.result;
            if let Some(error) = normalize_download_result(&download_result) {
                if let Some(staged_pdf_path) = download_outcome.staged_pdf_path.as_deref() {
                    let _ = discard_staged_pdf(staged_pdf_path);
                }
                download_attempts.push(download_attempt_json(
                    candidate_index,
                    candidate,
                    &download_result,
                    Some(&error),
                ));
                download_failures.push(DownloadCandidateFailure {
                    error,
                    candidate: candidate.clone(),
                    diagnostic: None,
                });
                continue;
            }

            download_attempts.push(download_attempt_json(
                candidate_index,
                candidate,
                &download_result,
                None,
            ));
            artifact.staged_pdf_path = download_outcome.staged_pdf_path.clone();
            successful_candidate = Some(candidate.clone());
            successful_download = Some(download_result);
            break;
        }

        let (selected_candidate, download_result) =
            match (successful_candidate, successful_download) {
                (Some(candidate), Some(result)) => (candidate, result),
                _ => {
                    let failure = select_representative_download_failure(&download_failures)
                        .unwrap_or_else(|| DownloadCandidateFailure {
                            error: ContractError::new(
                                FailureCode::DownloadInterrupted,
                                FailureStage::PdfDownload,
                                "all OA candidates failed before a PDF could be downloaded",
                            ),
                            candidate: oa_outcome.candidates[0].clone(),
                            diagnostic: None,
                        });
                    handle_download_failure(request, item, event_bus, &failure.error);
                    let mut failed_download = json!({
                        "selected_oa_url": failure.candidate.url.clone(),
                        "selected_oa_host": failure.candidate.host.clone(),
                        "download_status": "failed",
                        "download_attempts": download_attempts,
                    });
                    if let Some(diagnostic) = failure.diagnostic.as_ref() {
                        merge_json_value(
                            &mut failed_download,
                            &json!({ "download": failed_download_json(diagnostic) }),
                        );
                    }
                    merge_json(&mut artifact.source_json, &failed_download);
                    return ItemExecutionOutcome {
                        audits,
                        dedupe: noop_dedupe_decision(),
                        artifact,
                    };
                }
            };
        merge_json(
            &mut artifact.source_json,
            &json!({
                "selected_oa_url": selected_candidate.url.clone(),
                "selected_oa_host": selected_candidate.host.clone(),
                "download": {
                    "final_url": download_result.final_url.clone(),
                    "http_status": download_result.http_status,
                    "mime_type": download_result.mime_type.clone(),
                    "file_size": download_result.file_size,
                    "sha256": download_result.sha256.clone(),
                    "validated_as_pdf": download_result.validated_as_pdf
                },
                "download_attempts": download_attempts
            }),
        );

        let deduplicating = ItemStateMachine::transition(
            item,
            ItemState::Deduplicating,
            Some("dedupe check started".to_string()),
        );
        event_bus.emit_item_state_changed(ItemStateMachine::build_event(
            &request.task_id,
            item,
            request.updated_at.clone(),
            &deduplicating,
        ));

        let canonical_pdf_path = relative_pdf_path(item.seq_no);
        let dedupe = dedupe_service.decide(
            item,
            &metadata,
            &download_result,
            canonical_pdf_path.clone(),
        );
        merge_json(
            &mut artifact.source_json,
            &json!({
                "dedupe": {
                    "is_duplicate": dedupe.decision.is_duplicate,
                    "canonical_item_id": dedupe.decision.canonical_item_id.clone(),
                    "matched_by": dedupe.decision.matched_by.clone(),
                    "metadata_merged": dedupe.decision.metadata_merged,
                    "pdf_reused": dedupe.decision.pdf_reused
                }
            }),
        );

        if dedupe.decision.is_duplicate {
            if let Some(staged_pdf_path) = artifact.staged_pdf_path.as_deref() {
                let _ = discard_staged_pdf(staged_pdf_path);
            }
            artifact.staged_pdf_path = None;
            item.pdf_path = dedupe.canonical_pdf_path.clone();
            let canonical_item_id = dedupe
                .decision
                .canonical_item_id
                .clone()
                .unwrap_or_else(|| item.item_id.clone());
            let transition = ItemStateMachine::mark_duplicate(
                item,
                canonical_item_id.clone(),
                Some(canonical_item_id),
            );
            event_bus.emit_item_state_changed(ItemStateMachine::build_event(
                &request.task_id,
                item,
                request.updated_at.clone(),
                &transition,
            ));
            event_bus.append_log(
                &request.task_id,
                build_log_entry("deduplicate", "duplicate item skipped", &request.updated_at),
            );
        } else {
            item.metadata_path = Some(relative_metadata_path(item.seq_no));
            item.source_path = Some(relative_source_path(item.seq_no));
            item.pdf_path = dedupe.canonical_pdf_path.clone();

            let transition = ItemStateMachine::mark_completed(item, Some(item.item_id.clone()));
            event_bus.emit_item_state_changed(ItemStateMachine::build_event(
                &request.task_id,
                item,
                request.updated_at.clone(),
                &transition,
            ));
            event_bus.append_log(
                &request.task_id,
                build_log_entry("finalize_outputs", "item finalized", &request.updated_at),
            );
        }

        ItemExecutionOutcome {
            audits,
            dedupe: dedupe.decision,
            artifact,
        }
    }

    fn emit_summary(
        &self,
        request: &ExecuteTaskRequest,
        items: &[TaskItemRecord],
        event_bus: &mut InMemoryEventBus,
        step_offset: u64,
    ) {
        let summary = SummaryAggregator::snapshot(items);
        event_bus.emit_summary_updated(
            TaskSummaryUpdatedEvent {
                task_id: request.task_id.clone(),
                summary,
                occurred_at: request.updated_at.clone(),
            },
            request.control.now_ms + step_offset,
        );
    }
}

impl TaskExecutionReport {
    pub fn to_persisted_bundle(&self) -> Result<PersistedTaskBundle, ContractError> {
        let events = self
            .events
            .iter()
            .map(|event| {
                let serialized = serialize_event(event)?;
                let item_id = match event {
                    CoreEvent::TaskItemStateChanged(payload) => Some(payload.item_id.clone()),
                    _ => None,
                };
                let occurred_at = match event {
                    CoreEvent::TaskItemStateChanged(payload) => payload.occurred_at.clone(),
                    CoreEvent::TaskSummaryUpdated(payload) => payload.occurred_at.clone(),
                    CoreEvent::TaskLogBatch(payload) => payload
                        .entries
                        .last()
                        .map(|entry| entry.occurred_at.clone())
                        .unwrap_or_else(|| self.task.updated_at.clone()),
                    CoreEvent::TaskRecoveryDetected(payload) => payload.occurred_at.clone(),
                };

                Ok(TaskEventEnvelope {
                    task_id: self.task.task_id.clone(),
                    item_id,
                    event_name: serialized.event_name.to_string(),
                    payload_json: serialized.payload_json,
                    occurred_at,
                })
            })
            .collect::<Result<Vec<_>, ContractError>>()?;

        Ok(PersistedTaskBundle {
            task: self.task.clone(),
            items: self.items.clone(),
            events,
            audits: self.audits.clone(),
            mirror_state: MIRROR_STATE_READY.to_string(),
        })
    }
}

pub fn build_task_write_bundle(
    report: &TaskExecutionReport,
    artifacts: &TaskExecutionArtifacts,
) -> Result<TaskWriteBundle, ContractError> {
    let snapshot = report.to_persisted_bundle()?;
    let mut bundle = TaskWriteBundle::from_snapshot(snapshot);

    for artifact in &artifacts.item_artifacts {
        if let Some(metadata_json) = &artifact.metadata_json {
            bundle = bundle.with_item_metadata_json(artifact.seq_no, metadata_json.clone());
        }
        if let Some(source_json) = &artifact.source_json {
            bundle = bundle.with_item_source_json(artifact.seq_no, source_json.clone());
        }
        if let Some(staged_pdf_path) = &artifact.staged_pdf_path {
            bundle = bundle.with_item_staged_pdf_path(artifact.seq_no, staged_pdf_path.clone());
        }
    }

    Ok(bundle)
}

#[derive(Debug, Clone)]
struct ItemExecutionOutcome {
    audits: Vec<ProviderAttemptAudit>,
    dedupe: DedupeDecision,
    artifact: TaskExecutionItemArtifact,
}

#[derive(Debug, Clone)]
struct DownloadCandidateFailure {
    error: ContractError,
    candidate: OACandidate,
    diagnostic: Option<DownloadFailureDiagnostic>,
}

fn build_task_item(
    request: &ExecuteTaskRequest,
    task_paths: &TaskPaths,
    parsed: &ParsedInputItem,
) -> TaskItemRecord {
    let item_paths = task_paths.item(parsed.source_row_index);
    TaskItemRecord {
        item_id: format_item_id(&request.task_id, parsed.source_row_index),
        task_id: request.task_id.clone(),
        seq_no: parsed.source_row_index,
        raw_input: parsed.raw_input.clone(),
        normalized_doi: parsed.normalized_doi.clone(),
        source_row_index: parsed.source_row_index,
        state: ItemState::Pending,
        retryable: true,
        retry_count: 0,
        next_retry_at: None,
        failure_stage: None,
        failure_code: None,
        failure_message: None,
        duplicate_of: None,
        canonical_item_id: None,
        metadata_path: Some(relative_from_task_dir(
            &item_paths.metadata_json(),
            task_paths,
        )),
        pdf_path: None,
        source_path: Some(relative_from_task_dir(
            &item_paths.source_json(),
            task_paths,
        )),
    }
}

fn patch_audits(
    audits: Vec<ProviderAttemptAudit>,
    task_id: &str,
    item_id: &str,
    stage: &str,
) -> Vec<ProviderAttemptAudit> {
    audits
        .into_iter()
        .map(|audit| patch_audit(audit, task_id, item_id, stage))
        .collect()
}

fn patch_audit(
    mut audit: ProviderAttemptAudit,
    task_id: &str,
    item_id: &str,
    stage: &str,
) -> ProviderAttemptAudit {
    audit.task_id = task_id.to_string();
    audit.item_id = item_id.to_string();
    audit.stage = stage.to_string();
    audit
}

fn handle_metadata_failure(
    request: &ExecuteTaskRequest,
    item: &mut TaskItemRecord,
    event_bus: &mut InMemoryEventBus,
    error: &ContractError,
) {
    let transition = if error.code == FailureCode::MetadataNotFound {
        ItemStateMachine::mark_failed(
            item,
            FailureStage::MetadataResolution,
            error.code,
            error.message.clone(),
            false,
        )
    } else if ItemStateMachine::can_schedule_retry(
        item,
        request.runtime_config.retry_limit,
        task_stopping(request),
    ) {
        ItemStateMachine::schedule_retry(
            item,
            FailureStage::MetadataResolution,
            error.code,
            error.message.clone(),
            next_retry_at(&request.updated_at, request.control.retry_delay_ms),
        )
    } else {
        ItemStateMachine::mark_failed(
            item,
            FailureStage::MetadataResolution,
            error.code,
            error.message.clone(),
            true,
        )
    };
    event_bus.emit_item_state_changed(ItemStateMachine::build_event(
        &request.task_id,
        item,
        request.updated_at.clone(),
        &transition,
    ));
    event_bus.append_log(
        &request.task_id,
        build_log_entry("resolve_metadata", &error.message, &request.updated_at),
    );
}

fn handle_oa_failure(
    request: &ExecuteTaskRequest,
    item: &mut TaskItemRecord,
    event_bus: &mut InMemoryEventBus,
    error: &ContractError,
) {
    let transition = if ItemStateMachine::can_schedule_retry(
        item,
        request.runtime_config.retry_limit,
        task_stopping(request),
    ) {
        ItemStateMachine::schedule_retry(
            item,
            FailureStage::OaLookup,
            error.code,
            error.message.clone(),
            next_retry_at(&request.updated_at, request.control.retry_delay_ms),
        )
    } else {
        ItemStateMachine::mark_partial_success(
            item,
            FailureStage::OaLookup,
            error.code,
            error.message.clone(),
            true,
        )
    };
    event_bus.emit_item_state_changed(ItemStateMachine::build_event(
        &request.task_id,
        item,
        request.updated_at.clone(),
        &transition,
    ));
    event_bus.append_log(
        &request.task_id,
        build_log_entry("search_oa", &error.message, &request.updated_at),
    );
}

fn handle_download_failure(
    request: &ExecuteTaskRequest,
    item: &mut TaskItemRecord,
    event_bus: &mut InMemoryEventBus,
    error: &ContractError,
) {
    let transition = if ItemStateMachine::can_schedule_retry(
        item,
        request.runtime_config.retry_limit,
        task_stopping(request),
    ) {
        ItemStateMachine::schedule_retry(
            item,
            FailureStage::PdfDownload,
            error.code,
            error.message.clone(),
            next_retry_at(&request.updated_at, request.control.retry_delay_ms),
        )
    } else {
        ItemStateMachine::mark_partial_success(
            item,
            FailureStage::PdfDownload,
            error.code,
            error.message.clone(),
            true,
        )
    };
    event_bus.emit_item_state_changed(ItemStateMachine::build_event(
        &request.task_id,
        item,
        request.updated_at.clone(),
        &transition,
    ));
    event_bus.append_log(
        &request.task_id,
        build_log_entry("download_pdf", &error.message, &request.updated_at),
    );
}

fn task_stopping(request: &ExecuteTaskRequest) -> bool {
    request.control.is_stop_requested()
}

fn metadata_json(metadata: &ResolvedMetadata) -> Value {
    json!({
        "doi": metadata.doi.clone(),
        "title": metadata.title.clone(),
        "authors": metadata.authors.clone(),
        "first_author": metadata.first_author.clone(),
        "year": metadata.year,
        "venue": metadata.venue.clone(),
        "publisher": metadata.publisher.clone(),
        "source_provider": metadata.source_provider.clone(),
        "source_confidence": metadata.source_confidence,
        "completeness_score": metadata.completeness_score,
        "raw_payload_ref": metadata.raw_payload_ref.clone(),
    })
}

fn source_json(
    oa_candidates: Option<&[OACandidate]>,
    selected_candidate: Option<&OACandidate>,
    dedupe: Option<&DedupeOutcome>,
) -> Value {
    json!({
        "oa_candidates": oa_candidates
            .map(|candidates| candidates.to_vec())
            .unwrap_or_default(),
        "selected_oa_url": selected_candidate.map(|candidate| candidate.url.clone()),
        "selected_oa_host": selected_candidate.map(|candidate| candidate.host.clone()),
        "dedupe": dedupe.map(|outcome| json!({
            "is_duplicate": outcome.decision.is_duplicate,
            "canonical_item_id": outcome.decision.canonical_item_id.clone(),
            "matched_by": outcome.decision.matched_by.clone(),
            "metadata_merged": outcome.decision.metadata_merged,
            "pdf_reused": outcome.decision.pdf_reused,
        })),
    })
}

fn metadata_source_json(metadata: &ResolvedMetadata) -> Value {
    let arxiv_id = metadata
        .raw_payload_ref
        .as_deref()
        .and_then(|raw| raw.strip_prefix("arxiv://id/"));

    json!({
        "provider": metadata.source_provider.clone(),
        "raw_payload_ref": metadata.raw_payload_ref.clone(),
        "resolved_doi": metadata.doi.clone(),
        "arxiv_id": arxiv_id,
    })
}

fn failed_download_json(diagnostic: &DownloadFailureDiagnostic) -> Value {
    json!({
        "final_url": diagnostic.final_url.clone(),
        "http_status": diagnostic.http_status,
        "mime_type": diagnostic.mime_type.clone(),
        "body_prefix_kind": diagnostic.body_prefix_kind.clone(),
        "validated_as_pdf": false,
    })
}

fn download_attempt_json(
    candidate_index: usize,
    candidate: &OACandidate,
    result: &crate::DownloadResult,
    failure: Option<&ContractError>,
) -> Value {
    json!({
        "candidate_index": candidate_index,
        "source_provider": candidate.source_provider.clone(),
        "candidate_origin": candidate.candidate_origin.clone(),
        "original_url": candidate.original_url.clone(),
        "url": candidate.url.clone(),
        "host": candidate.host.clone(),
        "final_url": result.final_url.clone(),
        "http_status": result.http_status,
        "mime_type": result.mime_type.clone(),
        "result_status": failure
            .map(download_attempt_failure_status)
            .unwrap_or("ok"),
        "failure_code": failure.map(|error| error.code),
        "failure_message": failure.map(|error| error.message.clone()),
    })
}

fn failed_download_attempt_json(
    candidate_index: usize,
    candidate: &OACandidate,
    error: &ContractError,
    diagnostic: Option<&DownloadFailureDiagnostic>,
) -> Value {
    json!({
        "candidate_index": candidate_index,
        "source_provider": candidate.source_provider.clone(),
        "candidate_origin": candidate.candidate_origin.clone(),
        "original_url": candidate.original_url.clone(),
        "url": candidate.url.clone(),
        "host": candidate.host.clone(),
        "final_url": diagnostic.map(|value| value.final_url.clone()),
        "http_status": diagnostic.map(|value| value.http_status),
        "mime_type": diagnostic.map(|value| value.mime_type.clone()),
        "body_prefix_kind": diagnostic.map(|value| value.body_prefix_kind.clone()),
        "result_status": download_attempt_failure_status(error),
        "failure_code": error.code,
        "failure_message": error.message.clone(),
    })
}

fn download_attempt_failure_status(error: &ContractError) -> &'static str {
    match error.code {
        FailureCode::PdfForbidden => "forbidden",
        FailureCode::PdfInvalidContent => "invalid_content",
        FailureCode::DownloadInterrupted => "download_interrupted",
        _ => "failed",
    }
}

fn select_representative_download_failure(
    failures: &[DownloadCandidateFailure],
) -> Option<DownloadCandidateFailure> {
    failures
        .iter()
        .find(|failure| {
            failure
                .diagnostic
                .as_ref()
                .map(|diagnostic| diagnostic.body_prefix_kind == "site_challenge")
                .unwrap_or(false)
        })
        .or_else(|| {
            failures
                .iter()
                .find(|failure| failure.error.code == FailureCode::PdfForbidden)
        })
        .or_else(|| {
            failures
                .iter()
                .find(|failure| failure.error.code == FailureCode::DownloadInterrupted)
        })
        .or_else(|| failures.last())
        .cloned()
}

fn merge_json(target: &mut Option<Value>, extra: &Value) {
    match target {
        Some(existing) => merge_json_value(existing, extra),
        None => *target = Some(extra.clone()),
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

fn noop_dedupe_decision() -> DedupeDecision {
    DedupeDecision {
        is_duplicate: false,
        canonical_item_id: None,
        matched_by: None,
        metadata_merged: false,
        pdf_reused: false,
    }
}

fn relative_metadata_path(seq_no: u32) -> String {
    format!("items\\{}\\metadata.json", format_item_seq(seq_no))
}

fn relative_source_path(seq_no: u32) -> String {
    format!("items\\{}\\source.json", format_item_seq(seq_no))
}

fn relative_pdf_path(seq_no: u32) -> String {
    format!("items\\{}\\paper.pdf", format_item_seq(seq_no))
}

fn relative_from_task_dir(path: &std::path::Path, task_paths: &TaskPaths) -> String {
    path.strip_prefix(task_paths.task_dir())
        .unwrap_or(path)
        .to_string_lossy()
        .replace('/', "\\")
}

fn next_retry_at(base: &str, retry_delay_ms: u64) -> String {
    format!("{base}+{}ms", retry_delay_ms)
}

fn build_log_entry(stage: &str, message: &str, occurred_at: &str) -> TaskLogEntry {
    TaskLogEntry {
        level: LogLevel::Info,
        stage: stage.to_string(),
        message: message.to_string(),
        occurred_at: occurred_at.to_string(),
    }
}

trait ItemRecordExt {
    fn state_name(&self) -> String;
}

impl ItemRecordExt for TaskItemRecord {
    fn state_name(&self) -> String {
        match self.state {
            ItemState::Pending => "pending",
            ItemState::ResolvingMetadata => "resolving_metadata",
            ItemState::SearchingOa => "searching_oa",
            ItemState::DownloadingPdf => "downloading_pdf",
            ItemState::Deduplicating => "deduplicating",
            ItemState::RetryScheduled => "retry_scheduled",
            ItemState::SkippedDuplicate => "skipped_duplicate",
            ItemState::CancelRequested => "cancel_requested",
            ItemState::Cancelled => "cancelled",
            ItemState::Completed => "completed",
            ItemState::PartialSuccess => "partial_success",
            ItemState::Failed => "failed",
        }
        .to_string()
    }
}
