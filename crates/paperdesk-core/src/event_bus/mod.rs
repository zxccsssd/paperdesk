use crate::{
    ContractError, FailureCode, FailureStage, TaskItemStateChangedEvent, TaskLogBatchEvent,
    TaskLogEntry, TaskRecoveryDetectedEvent, TaskSummaryUpdatedEvent,
};

pub const TASK_ITEM_STATE_CHANGED_EVENT_NAME: &str = "task-item-state-changed";
pub const TASK_SUMMARY_UPDATED_EVENT_NAME: &str = "task-summary-updated";
pub const TASK_LOG_APPENDED_EVENT_NAME: &str = "task-log-appended";
pub const TASK_RECOVERY_DETECTED_EVENT_NAME: &str = "task-recovery-detected";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CoreEvent {
    TaskItemStateChanged(TaskItemStateChangedEvent),
    TaskSummaryUpdated(TaskSummaryUpdatedEvent),
    TaskLogBatch(TaskLogBatchEvent),
    TaskRecoveryDetected(TaskRecoveryDetectedEvent),
}

impl CoreEvent {
    pub fn event_name(&self) -> &'static str {
        match self {
            Self::TaskItemStateChanged(_) => TASK_ITEM_STATE_CHANGED_EVENT_NAME,
            Self::TaskSummaryUpdated(_) => TASK_SUMMARY_UPDATED_EVENT_NAME,
            Self::TaskLogBatch(_) => TASK_LOG_APPENDED_EVENT_NAME,
            Self::TaskRecoveryDetected(_) => TASK_RECOVERY_DETECTED_EVENT_NAME,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SerializedEvent {
    pub event_name: &'static str,
    pub payload_json: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EventBusConfig {
    pub summary_throttle_ms: u64,
    pub log_batch_size: usize,
}

impl Default for EventBusConfig {
    fn default() -> Self {
        Self {
            summary_throttle_ms: 400,
            log_batch_size: 8,
        }
    }
}

#[derive(Debug, Clone)]
pub struct InMemoryEventBus {
    config: EventBusConfig,
    last_summary_emit_ms: Option<u64>,
    pending_summary: Option<TaskSummaryUpdatedEvent>,
    pending_log_task_id: Option<String>,
    pending_logs: Vec<TaskLogEntry>,
    dispatched: Vec<CoreEvent>,
}

impl InMemoryEventBus {
    pub fn new(config: EventBusConfig) -> Self {
        Self {
            config,
            last_summary_emit_ms: None,
            pending_summary: None,
            pending_log_task_id: None,
            pending_logs: Vec::new(),
            dispatched: Vec::new(),
        }
    }

    pub fn emit_item_state_changed(&mut self, event: TaskItemStateChangedEvent) {
        self.dispatched.push(CoreEvent::TaskItemStateChanged(event));
    }

    pub fn emit_summary_updated(&mut self, event: TaskSummaryUpdatedEvent, now_ms: u64) {
        match self.last_summary_emit_ms {
            None => {
                self.last_summary_emit_ms = Some(now_ms);
                self.dispatched.push(CoreEvent::TaskSummaryUpdated(event));
            }
            Some(last_emit_ms)
                if now_ms.saturating_sub(last_emit_ms) >= self.config.summary_throttle_ms =>
            {
                self.last_summary_emit_ms = Some(now_ms);
                self.dispatched.push(CoreEvent::TaskSummaryUpdated(event));
            }
            Some(_) => {
                self.pending_summary = Some(event);
            }
        }
    }

    pub fn emit_recovery_detected(&mut self, event: TaskRecoveryDetectedEvent) {
        self.dispatched.push(CoreEvent::TaskRecoveryDetected(event));
    }

    pub fn append_log(&mut self, task_id: &str, entry: TaskLogEntry) {
        if let Some(current_task_id) = &self.pending_log_task_id {
            if current_task_id != task_id {
                self.flush_logs();
            }
        }

        self.pending_log_task_id = Some(task_id.to_string());
        self.pending_logs.push(entry);

        if self.pending_logs.len() >= self.config.log_batch_size {
            self.flush_logs();
        }
    }

    pub fn flush(&mut self) {
        if let Some(summary) = self.pending_summary.take() {
            self.dispatched.push(CoreEvent::TaskSummaryUpdated(summary));
        }
        self.flush_logs();
    }

    pub fn into_events(mut self) -> Vec<CoreEvent> {
        self.flush();
        self.dispatched
    }

    fn flush_logs(&mut self) {
        if self.pending_logs.is_empty() {
            self.pending_log_task_id = None;
            return;
        }

        let event = TaskLogBatchEvent {
            task_id: self
                .pending_log_task_id
                .take()
                .unwrap_or_else(|| "unknown-task".to_string()),
            entries: std::mem::take(&mut self.pending_logs),
        };
        self.dispatched.push(CoreEvent::TaskLogBatch(event));
    }
}

pub fn serialize_event(event: &CoreEvent) -> Result<SerializedEvent, ContractError> {
    let payload_json = match event {
        CoreEvent::TaskItemStateChanged(payload) => serde_json::to_string(payload),
        CoreEvent::TaskSummaryUpdated(payload) => serde_json::to_string(payload),
        CoreEvent::TaskLogBatch(payload) => serde_json::to_string(payload),
        CoreEvent::TaskRecoveryDetected(payload) => serde_json::to_string(payload),
    }
    .map_err(|error| {
        ContractError::new(
            FailureCode::InternalError,
            FailureStage::Unknown,
            format!("failed to serialize event payload: {error}"),
        )
    })?;

    Ok(SerializedEvent {
        event_name: event.event_name(),
        payload_json,
    })
}
