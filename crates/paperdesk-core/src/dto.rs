use crate::{AppSettings, HealthCheckResult, TaskItemRecord, TaskRecord};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateTaskPayload {
    pub display_name: String,
    pub input_source_type: String,
    pub raw_input_lines: Vec<String>,
    pub import_file_name: Option<String>,
    pub runtime_config_override: Option<CreateTaskRuntimeConfigOverride>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateTaskRuntimeConfigOverride {
    pub metadata_concurrency: Option<u16>,
    pub download_concurrency: Option<u16>,
    pub metadata_timeout_secs: Option<u64>,
    pub download_timeout_secs: Option<u64>,
    pub retry_limit: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateTaskResponse {
    pub task_id: String,
    pub status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryItemsPayload {
    pub task_id: String,
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskFilter {
    pub statuses: Vec<String>,
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskListItem {
    pub task_id: String,
    pub display_name: String,
    pub status: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskDetailResponse {
    pub task: TaskRecord,
    pub items: Vec<TaskItemRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetTaskItemsResponse {
    pub task_id: String,
    pub items: Vec<TaskItemRecord>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskProviderAttemptView {
    pub item_id: String,
    pub provider_name: String,
    pub stage: String,
    pub result_status: String,
    pub error_code: Option<crate::FailureCode>,
    pub latency_ms: u64,
    pub created_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GetTaskProviderAttemptsResponse {
    pub task_id: String,
    pub attempts: Vec<TaskProviderAttemptView>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsPayload {
    pub workspace_root: String,
    pub tasks_root: String,
    pub db_path: String,
    pub metadata_concurrency_default: u16,
    pub download_concurrency_default: u16,
    pub metadata_timeout_secs: u64,
    pub download_timeout_secs: u64,
    pub retry_limit_default: u8,
    pub provider_profiles: Vec<ProviderSettingsInput>,
    pub llm_provider_config: LlmProviderSettingsInput,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderSettingsInput {
    pub provider_name: String,
    pub enabled: bool,
    pub contact_email: Option<String>,
    pub api_key: Option<String>,
    pub base_url: String,
    pub max_concurrency: u16,
    pub min_request_interval_ms: u64,
    pub max_attempts: u8,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
    pub daily_budget: Option<u32>,
    pub user_agent_suffix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmProviderSettingsInput {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model_name: String,
    pub timeout_secs: u64,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsResponse {
    pub settings: AppSettings,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestLlmProviderPayload {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model_name: String,
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TestLlmProviderResponse {
    pub result: HealthCheckResult,
}
