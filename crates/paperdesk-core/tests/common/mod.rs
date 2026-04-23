use paperdesk_core::storage::repository::{
    PersistedTaskBundle, TaskEventEnvelope, MIRROR_STATE_READY,
};
use paperdesk_core::summary::SummaryAggregator;
use paperdesk_core::{
    FailureCode, FailureStage, ItemState, ProviderAttemptAudit, ProviderKind, TaskItemRecord,
    TaskRecord, TaskRuntimeConfig, TaskStatus,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn temp_dir(label: &str) -> PathBuf {
    let unique = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time should be after epoch")
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("paperdesk_{label}_{unique}"));
    fs::create_dir_all(&dir).expect("temp directory should be created");
    dir
}

#[allow(dead_code)]
pub fn runtime_config() -> TaskRuntimeConfig {
    TaskRuntimeConfig {
        metadata_concurrency: 4,
        download_concurrency: 2,
        metadata_timeout_secs: 15,
        download_timeout_secs: 90,
        retry_limit: 2,
    }
}

#[allow(dead_code)]
pub fn sample_task(
    task_id: &str,
    tasks_root: &Path,
    items: &[TaskItemRecord],
    status: TaskStatus,
) -> TaskRecord {
    let summary_snapshot = SummaryAggregator::snapshot(items);
    TaskRecord {
        task_id: task_id.to_string(),
        display_name: format!("task-{task_id}"),
        status,
        task_dir: tasks_root.join(task_id).to_string_lossy().into_owned(),
        created_at: "2026-04-22T00:00:00Z".to_string(),
        updated_at: "2026-04-22T00:00:05Z".to_string(),
        runtime_config: runtime_config(),
        summary_snapshot,
        recovery_cursor: None,
    }
}

#[allow(dead_code)]
pub fn sample_item(task_id: &str, seq_no: u32, state: ItemState) -> TaskItemRecord {
    let formatted_seq = format!("{seq_no:03}");
    TaskItemRecord {
        item_id: format!("item_{formatted_seq}"),
        task_id: task_id.to_string(),
        seq_no,
        raw_input: format!("10.1000/{seq_no}"),
        normalized_doi: format!("10.1000/{seq_no}"),
        source_row_index: seq_no,
        state,
        retryable: matches!(state, ItemState::RetryScheduled | ItemState::PartialSuccess),
        retry_count: if matches!(state, ItemState::RetryScheduled) {
            1
        } else {
            0
        },
        next_retry_at: if matches!(state, ItemState::RetryScheduled) {
            Some("2026-04-22T00:01:00Z".to_string())
        } else {
            None
        },
        failure_stage: if matches!(state, ItemState::RetryScheduled) {
            Some(FailureStage::OaLookup)
        } else {
            None
        },
        failure_code: if matches!(state, ItemState::RetryScheduled) {
            Some(FailureCode::OaNotFound)
        } else {
            None
        },
        failure_message: if matches!(state, ItemState::RetryScheduled) {
            Some("no OA candidate returned".to_string())
        } else {
            None
        },
        duplicate_of: None,
        canonical_item_id: Some(format!("item_{formatted_seq}")),
        metadata_path: Some(format!("items\\{formatted_seq}\\metadata.json")),
        pdf_path: if matches!(state, ItemState::Completed | ItemState::PartialSuccess) {
            Some(format!("items\\{formatted_seq}\\paper.pdf"))
        } else {
            None
        },
        source_path: Some(format!("items\\{formatted_seq}\\source.json")),
    }
}

#[allow(dead_code)]
pub fn sample_event(task_id: &str, item_id: Option<&str>) -> TaskEventEnvelope {
    TaskEventEnvelope {
        task_id: task_id.to_string(),
        item_id: item_id.map(|value| value.to_string()),
        event_name: "task-item-state-changed".to_string(),
        payload_json: "{\"message\":\"fixture\"}".to_string(),
        occurred_at: "2026-04-22T00:00:03Z".to_string(),
    }
}

#[allow(dead_code)]
pub fn sample_audit(task_id: &str, item_id: &str) -> ProviderAttemptAudit {
    ProviderAttemptAudit {
        attempt_id: format!("attempt-{item_id}"),
        task_id: task_id.to_string(),
        item_id: item_id.to_string(),
        provider_name: "fixture-metadata".to_string(),
        provider_kind: ProviderKind::Metadata,
        stage: "resolve_metadata".to_string(),
        request_key: format!("request-{item_id}"),
        http_status: Some(200),
        result_status: "ok".to_string(),
        error_code: None,
        latency_ms: 5,
        attempt_no: 1,
        budget_cost: 1,
        started_at: "2026-04-22T00:00:00Z".to_string(),
        finished_at: "2026-04-22T00:00:01Z".to_string(),
    }
}

#[allow(dead_code)]
pub fn sample_bundle(
    task_id: &str,
    tasks_root: &Path,
    items: Vec<TaskItemRecord>,
    status: TaskStatus,
) -> PersistedTaskBundle {
    PersistedTaskBundle {
        task: sample_task(task_id, tasks_root, &items, status),
        items: items.clone(),
        events: vec![sample_event(
            task_id,
            items.first().map(|item| item.item_id.as_str()),
        )],
        audits: items
            .iter()
            .map(|item| sample_audit(task_id, &item.item_id))
            .collect(),
        mirror_state: MIRROR_STATE_READY.to_string(),
    }
}
