mod sqlite;

use crate::{
    AppSettings, ContractError, GetTaskItemsResponse, GetTaskProviderAttemptsResponse,
    ProviderAttemptAudit, TaskDetailResponse, TaskFilter, TaskItemRecord, TaskListItem, TaskRecord,
};

pub use sqlite::*;

pub const MIRROR_STATE_READY: &str = "ready";
pub const MIRROR_STATE_PENDING_REPAIR: &str = "pending_repair";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskEventEnvelope {
    pub task_id: String,
    pub item_id: Option<String>,
    pub event_name: String,
    pub payload_json: String,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersistedTaskBundle {
    pub task: TaskRecord,
    pub items: Vec<TaskItemRecord>,
    pub events: Vec<TaskEventEnvelope>,
    pub audits: Vec<ProviderAttemptAudit>,
    pub mirror_state: String,
}

pub trait TaskRepository: Send + Sync {
    fn create_task_snapshot(
        &self,
        task: &TaskRecord,
        items: &[TaskItemRecord],
    ) -> Result<(), ContractError>;

    fn list_tasks(&self) -> Result<Vec<TaskListItem>, ContractError>;

    fn get_task(&self, task_id: &str) -> Result<Option<TaskRecord>, ContractError>;

    fn get_task_detail(&self, task_id: &str) -> Result<Option<TaskDetailResponse>, ContractError>;

    fn get_task_items(
        &self,
        task_id: &str,
        filter: &TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError>;

    fn get_task_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError>;

    fn update_task(&self, task: &TaskRecord) -> Result<(), ContractError>;

    fn upsert_task_item(&self, item: &TaskItemRecord) -> Result<(), ContractError>;
}

pub trait TaskEventRepository: Send + Sync {
    fn append_event(&self, event: &TaskEventEnvelope) -> Result<(), ContractError>;
}

pub trait ProviderAttemptRepository: Send + Sync {
    fn append_attempt(&self, audit: &ProviderAttemptAudit) -> Result<(), ContractError>;
}

pub trait SettingsRepository: Send + Sync {
    fn load_settings(&self) -> Result<Option<AppSettings>, ContractError>;

    fn save_settings(&self, settings: &AppSettings) -> Result<(), ContractError>;
}

pub trait MigrationRepository: Send + Sync {
    fn applied_version(&self) -> Result<u32, ContractError>;

    fn migrate_to_latest(&self) -> Result<u32, ContractError>;
}

pub trait TaskBundleRepository: Send + Sync {
    fn save_task_bundle(&self, bundle: &PersistedTaskBundle) -> Result<(), ContractError>;

    fn load_task_bundle(&self, task_id: &str)
        -> Result<Option<PersistedTaskBundle>, ContractError>;

    fn set_task_mirror_state(&self, task_id: &str, mirror_state: &str)
        -> Result<(), ContractError>;
}
