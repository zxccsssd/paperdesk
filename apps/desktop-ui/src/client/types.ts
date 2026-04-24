export interface CreateTaskRuntimeConfigOverride {
  metadata_concurrency: number | null;
  download_concurrency: number | null;
  metadata_timeout_secs: number | null;
  download_timeout_secs: number | null;
  retry_limit: number | null;
}

export interface CreateTaskPayload {
  display_name: string;
  input_source_type: string;
  raw_input_lines: string[];
  import_file_name: string | null;
  runtime_config_override: CreateTaskRuntimeConfigOverride | null;
}

export interface CreateTaskResponse {
  task_id: string;
  status: string;
}

export interface RetryItemsPayload {
  task_id: string;
  item_ids: string[];
}

export interface TaskFilter {
  statuses: string[];
  search: string | null;
}

export interface TaskListItem {
  task_id: string;
  display_name: string;
  status: string;
  updated_at: string;
}

export interface TaskRuntimeConfig {
  metadata_concurrency: number;
  download_concurrency: number;
  metadata_timeout_secs: number;
  download_timeout_secs: number;
  retry_limit: number;
}

export interface TaskSummarySnapshot {
  total_items: number;
  completed_items: number;
  partial_success_items: number;
  failed_items: number;
  cancelled_items: number;
  duplicate_items: number;
}

export interface TaskRecord {
  task_id: string;
  display_name: string;
  status: string;
  task_dir: string;
  created_at: string;
  updated_at: string;
  runtime_config: TaskRuntimeConfig;
  summary_snapshot: TaskSummarySnapshot;
  recovery_cursor: string | null;
}

export interface TaskItemRecord {
  item_id: string;
  task_id: string;
  seq_no: number;
  raw_input: string;
  normalized_doi: string;
  source_row_index: number;
  state: string;
  retryable: boolean;
  retry_count: number;
  next_retry_at: string | null;
  failure_stage: string | null;
  failure_code: string | null;
  failure_message: string | null;
  duplicate_of: string | null;
  canonical_item_id: string | null;
  metadata_path: string | null;
  pdf_path: string | null;
  source_path: string | null;
}

export interface TaskDetailResponse {
  task: TaskRecord;
  items: TaskItemRecord[];
}

export interface GetTaskItemsResponse {
  task_id: string;
  items: TaskItemRecord[];
}

export interface TaskProviderAttemptView {
  item_id: string;
  provider_name: string;
  stage: string;
  result_status: string;
  error_code: string | null;
  latency_ms: number;
  created_at: string;
}

export interface GetTaskProviderAttemptsResponse {
  task_id: string;
  attempts: TaskProviderAttemptView[];
}

export interface RetryPolicyDraft {
  max_attempts: number;
}

export interface ProviderProfile {
  provider_name: string;
  enabled: boolean;
  contact_email: string | null;
  api_key: string | null;
  base_url: string;
  max_concurrency: number;
  min_request_interval_ms: number;
  retry_policy: {
    max_attempts: number;
    retryable_status_codes: number[];
    retryable_error_kinds: string[];
  };
  backoff_policy: {
    strategy: string;
    base_delay_ms: number;
    max_delay_ms: number;
  };
  daily_budget: number | null;
  user_agent_suffix: string | null;
}

export interface LlmProviderConfig {
  base_url: string;
  api_key: string | null;
  model_name: string;
  timeout_secs: number;
  enabled: boolean;
}

export interface AppSettings {
  workspace_root: string;
  tasks_root: string;
  db_path: string;
  metadata_concurrency_default: number;
  download_concurrency_default: number;
  metadata_timeout_secs: number;
  download_timeout_secs: number;
  retry_limit_default: number;
  provider_profiles: ProviderProfile[];
  llm_provider_config: LlmProviderConfig;
}

export interface ProviderSettingsInput {
  provider_name: string;
  enabled: boolean;
  contact_email: string | null;
  api_key: string | null;
  base_url: string;
  max_concurrency: number;
  min_request_interval_ms: number;
  max_attempts: number;
  base_delay_ms: number;
  max_delay_ms: number;
  daily_budget: number | null;
  user_agent_suffix: string | null;
}

export interface LlmProviderSettingsInput {
  base_url: string;
  api_key: string | null;
  model_name: string;
  timeout_secs: number;
  enabled: boolean;
}

export interface SettingsPayload {
  workspace_root: string;
  tasks_root: string;
  db_path: string;
  metadata_concurrency_default: number;
  download_concurrency_default: number;
  metadata_timeout_secs: number;
  download_timeout_secs: number;
  retry_limit_default: number;
  provider_profiles: ProviderSettingsInput[];
  llm_provider_config: LlmProviderSettingsInput;
}

export interface SettingsResponse {
  settings: AppSettings;
}

export interface HealthCheckResult {
  ok: boolean;
  provider_name: string;
  checked_at: string;
  message: string;
}

export interface TestLlmProviderPayload {
  base_url: string;
  api_key: string | null;
  model_name: string;
  timeout_secs: number;
}

export interface TestLlmProviderResponse {
  result: HealthCheckResult;
}

export interface TaskItemStateChangedEvent {
  task_id: string;
  item_id: string;
  seq_no: number;
  previous_state: string;
  current_state: string;
  occurred_at: string;
  message: string | null;
}

export interface TaskSummaryUpdatedEvent {
  task_id: string;
  summary: TaskSummarySnapshot;
  occurred_at: string;
}

export interface TaskLogEntry {
  level: string;
  stage: string;
  message: string;
  occurred_at: string;
}

export interface TaskLogBatchEvent {
  task_id: string;
  entries: TaskLogEntry[];
}

export interface TaskRecoveryDetectedEvent {
  task_id: string;
  recovered_states: string[];
  occurred_at: string;
  message: string;
}

export type PaperdeskEvent =
  | { type: "task-item-state-changed"; payload: TaskItemStateChangedEvent }
  | { type: "task-summary-updated"; payload: TaskSummaryUpdatedEvent }
  | { type: "task-log-appended"; payload: TaskLogBatchEvent }
  | { type: "task-recovery-detected"; payload: TaskRecoveryDetectedEvent };

export type Unsubscribe = () => void | Promise<void>;

export interface PaperdeskClient {
  createTask(payload: CreateTaskPayload): Promise<CreateTaskResponse>;
  startTask(taskId: string): Promise<void>;
  stopTask(taskId: string): Promise<void>;
  retryItems(payload: RetryItemsPayload): Promise<void>;
  listTasks(): Promise<TaskListItem[]>;
  getTaskDetail(taskId: string): Promise<TaskDetailResponse>;
  getTaskItems(taskId: string, filter: TaskFilter): Promise<GetTaskItemsResponse>;
  getTaskProviderAttempts(taskId: string): Promise<GetTaskProviderAttemptsResponse>;
  openTaskDir(taskId: string): Promise<string>;
  getSettings(): Promise<SettingsResponse>;
  saveSettings(payload: SettingsPayload): Promise<SettingsResponse>;
  testLlmProvider(
    payload: TestLlmProviderPayload,
  ): Promise<TestLlmProviderResponse>;
  subscribe(listener: (event: PaperdeskEvent) => void): Promise<Unsubscribe>;
}
