import {
  AppSettings,
  CreateTaskPayload,
  CreateTaskResponse,
  GetTaskItemsResponse,
  GetTaskProviderAttemptsResponse,
  PaperdeskClient,
  PaperdeskEvent,
  RetryItemsPayload,
  SettingsPayload,
  SettingsResponse,
  TaskDetailResponse,
  TaskFilter,
  TaskItemRecord,
  TaskListItem,
  TestLlmProviderPayload,
  TestLlmProviderResponse,
  Unsubscribe,
} from "./types";
import {
  sampleSettings,
  sampleTaskDetail,
  sampleTaskItemStateChangedEvent,
  sampleTaskSummaryUpdatedEvent,
} from "../mocks/contract_samples";

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export function createMockClient(): PaperdeskClient {
  let settings = clone(sampleSettings);
  const detailById = new Map<string, TaskDetailResponse>([
    [sampleTaskDetail.task.task_id, clone(sampleTaskDetail)],
  ]);
  const listeners = new Set<(event: PaperdeskEvent) => void>();

  const emit = (event: PaperdeskEvent) => {
    listeners.forEach((listener) => listener(event));
  };

  const listFromDetails = (): TaskListItem[] =>
    Array.from(detailById.values()).map((detail) => ({
      task_id: detail.task.task_id,
      display_name: detail.task.display_name,
      status: detail.task.status,
      updated_at: detail.task.updated_at,
    }));

  const findItems = (taskId: string, filter: TaskFilter): TaskItemRecord[] => {
    const detail = detailById.get(taskId);
    if (!detail) {
      return [];
    }

    return detail.items.filter((item) => {
      const statusOk =
        filter.statuses.length === 0 || filter.statuses.includes(item.state);
      const search = filter.search?.trim().toLowerCase();
      const searchOk =
        !search ||
        item.raw_input.toLowerCase().includes(search) ||
        item.normalized_doi.toLowerCase().includes(search);
      return statusOk && searchOk;
    });
  };

  return {
    async createTask(payload: CreateTaskPayload): Promise<CreateTaskResponse> {
      const taskId = `task_${Date.now()}`;
      const items = payload.raw_input_lines
        .filter((line) => line.trim().length > 0)
        .map((line, index) => ({
          item_id: `item_${String(index + 1).padStart(3, "0")}`,
          task_id: taskId,
          seq_no: index + 1,
          raw_input: line.trim(),
          normalized_doi: line.trim().toLowerCase(),
          source_row_index: index + 1,
          state: "pending",
          retryable: true,
          retry_count: 0,
          next_retry_at: null,
          failure_stage: null,
          failure_code: null,
          failure_message: null,
          duplicate_of: null,
          canonical_item_id: null,
          metadata_path: `items\\${String(index + 1).padStart(3, "0")}\\metadata.json`,
          pdf_path: null,
          source_path: `items\\${String(index + 1).padStart(3, "0")}\\source.json`,
        }));

      detailById.set(taskId, {
        task: {
          task_id: taskId,
          display_name: payload.display_name,
          status: "draft",
          task_dir: `${settings.tasks_root}\\${taskId}`,
          created_at: new Date().toISOString(),
          updated_at: new Date().toISOString(),
          runtime_config: {
            metadata_concurrency:
              payload.runtime_config_override?.metadata_concurrency ??
              settings.metadata_concurrency_default,
            download_concurrency:
              payload.runtime_config_override?.download_concurrency ??
              settings.download_concurrency_default,
            metadata_timeout_secs:
              payload.runtime_config_override?.metadata_timeout_secs ??
              settings.metadata_timeout_secs,
            download_timeout_secs:
              payload.runtime_config_override?.download_timeout_secs ??
              settings.download_timeout_secs,
            retry_limit:
              payload.runtime_config_override?.retry_limit ??
              settings.retry_limit_default,
          },
          summary_snapshot: {
            total_items: items.length,
            completed_items: 0,
            partial_success_items: 0,
            failed_items: 0,
            cancelled_items: 0,
            duplicate_items: 0,
          },
          recovery_cursor: null,
        },
        items,
      });

      return {
        task_id: taskId,
        status: "draft",
      };
    },

    async startTask(taskId: string): Promise<void> {
      const detail = detailById.get(taskId);
      if (!detail) {
        return;
      }

      detail.task.status = "running";
      detail.task.updated_at = new Date().toISOString();

      const firstPending = detail.items.find((item) => item.state === "pending");
      if (firstPending) {
        firstPending.state = "resolving_metadata";
        emit({
          type: "task-item-state-changed",
          payload: {
            ...sampleTaskItemStateChangedEvent,
            task_id: taskId,
            item_id: firstPending.item_id,
            seq_no: firstPending.seq_no,
            occurred_at: new Date().toISOString(),
          },
        });
      }

      emit({
        type: "task-summary-updated",
        payload: {
          ...sampleTaskSummaryUpdatedEvent,
          task_id: taskId,
          occurred_at: new Date().toISOString(),
          summary: detail.task.summary_snapshot,
        },
      });
    },

    async stopTask(taskId: string): Promise<void> {
      const detail = detailById.get(taskId);
      if (!detail) {
        return;
      }
      detail.task.status = "stopping";
      detail.task.updated_at = new Date().toISOString();
    },

    async retryItems(payload: RetryItemsPayload): Promise<void> {
      const detail = detailById.get(payload.task_id);
      if (!detail) {
        return;
      }
      detail.items = detail.items.map((item) =>
        payload.item_ids.includes(item.item_id)
          ? {
              ...item,
              state: "pending",
              retryable: true,
              retry_count: 0,
              next_retry_at: null,
              failure_stage: null,
              failure_code: null,
              failure_message: null,
            }
          : item,
      );
      detail.task.status = "queued";
      detail.task.updated_at = new Date().toISOString();
    },

    async listTasks(): Promise<TaskListItem[]> {
      return listFromDetails();
    },

    async getTaskDetail(taskId: string): Promise<TaskDetailResponse> {
      const detail = detailById.get(taskId);
      if (!detail) {
        throw new Error(`Task ${taskId} not found`);
      }
      return clone(detail);
    },

    async getTaskItems(
      taskId: string,
      filter: TaskFilter,
    ): Promise<GetTaskItemsResponse> {
      return {
        task_id: taskId,
        items: clone(findItems(taskId, filter)),
      };
    },

    async getTaskProviderAttempts(
      taskId: string,
    ): Promise<GetTaskProviderAttemptsResponse> {
      return {
        task_id: taskId,
        attempts: [],
      };
    },

    async openTaskDir(taskId: string): Promise<string> {
      return detailById.get(taskId)?.task.task_dir ?? `${settings.tasks_root}\\${taskId}`;
    },

    async getSettings(): Promise<SettingsResponse> {
      return { settings: clone(settings) };
    },

    async saveSettings(payload: SettingsPayload): Promise<SettingsResponse> {
      settings = {
        ...settings,
        ...payload,
        provider_profiles: payload.provider_profiles.map((profile) => ({
          provider_name: profile.provider_name,
          enabled: profile.enabled,
          contact_email: profile.contact_email,
          api_key: profile.api_key,
          base_url: profile.base_url,
          max_concurrency: profile.max_concurrency,
          min_request_interval_ms: profile.min_request_interval_ms,
          retry_policy: {
            max_attempts: profile.max_attempts,
            retryable_status_codes: [],
            retryable_error_kinds: [],
          },
          backoff_policy: {
            strategy: "exponential_jitter",
            base_delay_ms: profile.base_delay_ms,
            max_delay_ms: profile.max_delay_ms,
          },
          daily_budget: profile.daily_budget,
          user_agent_suffix: profile.user_agent_suffix,
        })),
      } as AppSettings;
      return { settings: clone(settings) };
    },

    async testLlmProvider(
      payload: TestLlmProviderPayload,
    ): Promise<TestLlmProviderResponse> {
      return {
        result: {
          ok: true,
          provider_name: "mock-llm",
          checked_at: new Date().toISOString(),
          message: `mock connection to ${payload.base_url} is healthy`,
        },
      };
    },

    async subscribe(listener: (event: PaperdeskEvent) => void): Promise<Unsubscribe> {
      listeners.add(listener);
      return () => {
        listeners.delete(listener);
      };
    },
  };
}
