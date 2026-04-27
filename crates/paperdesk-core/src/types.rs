use crate::{FailureCode, FailureStage, ItemState, ProviderKind, RetryBackoffStrategy, TaskStatus};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppSettings {
    pub workspace_root: String,
    pub tasks_root: String,
    pub db_path: String,
    pub metadata_concurrency_default: u16,
    pub download_concurrency_default: u16,
    pub metadata_timeout_secs: u64,
    pub download_timeout_secs: u64,
    pub retry_limit_default: u8,
    pub provider_profiles: Vec<ProviderProfile>,
    pub llm_provider_config: LlmProviderConfig,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderProfile {
    pub provider_name: String,
    pub enabled: bool,
    pub contact_email: Option<String>,
    pub api_key: Option<String>,
    pub base_url: String,
    pub max_concurrency: u16,
    pub min_request_interval_ms: u64,
    pub retry_policy: RetryPolicy,
    pub backoff_policy: BackoffPolicy,
    pub daily_budget: Option<u32>,
    pub user_agent_suffix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RetryPolicy {
    pub max_attempts: u8,
    pub retryable_status_codes: Vec<u16>,
    pub retryable_error_kinds: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct BackoffPolicy {
    pub strategy: RetryBackoffStrategy,
    pub base_delay_ms: u64,
    pub max_delay_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmProviderConfig {
    pub base_url: String,
    pub api_key: Option<String>,
    pub model_name: String,
    pub timeout_secs: u64,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRuntimeConfig {
    pub metadata_concurrency: u16,
    pub download_concurrency: u16,
    pub metadata_timeout_secs: u64,
    pub download_timeout_secs: u64,
    pub retry_limit: u8,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskSummarySnapshot {
    pub total_items: u32,
    pub completed_items: u32,
    pub partial_success_items: u32,
    pub failed_items: u32,
    pub cancelled_items: u32,
    pub duplicate_items: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecord {
    pub task_id: String,
    pub display_name: String,
    pub status: TaskStatus,
    pub task_dir: String,
    pub created_at: String,
    pub updated_at: String,
    pub runtime_config: TaskRuntimeConfig,
    pub summary_snapshot: TaskSummarySnapshot,
    pub recovery_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskItemRecord {
    pub item_id: String,
    pub task_id: String,
    pub seq_no: u32,
    pub raw_input: String,
    pub normalized_doi: String,
    pub source_row_index: u32,
    pub state: ItemState,
    pub retryable: bool,
    pub retry_count: u8,
    pub next_retry_at: Option<String>,
    pub failure_stage: Option<FailureStage>,
    pub failure_code: Option<FailureCode>,
    pub failure_message: Option<String>,
    pub duplicate_of: Option<String>,
    pub canonical_item_id: Option<String>,
    pub metadata_path: Option<String>,
    pub pdf_path: Option<String>,
    pub source_path: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedMetadata {
    pub doi: String,
    pub title: String,
    pub authors: Vec<String>,
    pub first_author: Option<String>,
    pub year: Option<u16>,
    pub venue: Option<String>,
    pub publisher: Option<String>,
    pub source_provider: String,
    pub source_confidence: u8,
    pub completeness_score: u8,
    pub raw_payload_ref: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OACandidate {
    pub url: String,
    pub host: String,
    pub license: Option<String>,
    pub version: Option<String>,
    pub source_provider: String,
    pub access_check_status: String,
    pub priority: u8,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub candidate_origin: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadResult {
    pub final_url: String,
    pub http_status: u16,
    pub mime_type: String,
    pub file_size: u64,
    pub sha256: String,
    pub saved_path: String,
    pub validated_as_pdf: bool,
    pub error_code: Option<FailureCode>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DownloadFailureDiagnostic {
    pub final_url: String,
    pub http_status: u16,
    pub mime_type: String,
    pub body_prefix_kind: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DedupeDecision {
    pub is_duplicate: bool,
    pub canonical_item_id: Option<String>,
    pub matched_by: Option<String>,
    pub metadata_merged: bool,
    pub pdf_reused: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderAttemptAudit {
    pub attempt_id: String,
    pub task_id: String,
    pub item_id: String,
    pub provider_name: String,
    pub provider_kind: ProviderKind,
    pub stage: String,
    pub request_key: String,
    pub http_status: Option<u16>,
    pub result_status: String,
    pub error_code: Option<FailureCode>,
    pub latency_ms: u64,
    pub attempt_no: u8,
    pub budget_cost: u32,
    pub started_at: String,
    pub finished_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HealthCheckResult {
    pub ok: bool,
    pub provider_name: String,
    pub checked_at: String,
    pub message: String,
}
