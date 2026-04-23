use crate::{ItemState, LogLevel, TaskSummarySnapshot};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItemStateChangedEvent {
    pub task_id: String,
    pub item_id: String,
    pub seq_no: u32,
    pub previous_state: ItemState,
    pub current_state: ItemState,
    pub occurred_at: String,
    pub message: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSummaryUpdatedEvent {
    pub task_id: String,
    pub summary: TaskSummarySnapshot,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLogEntry {
    pub level: LogLevel,
    pub stage: String,
    pub message: String,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskLogBatchEvent {
    pub task_id: String,
    pub entries: Vec<TaskLogEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecoveryDetectedEvent {
    pub task_id: String,
    pub recovered_states: Vec<ItemState>,
    pub occurred_at: String,
    pub message: String,
}
