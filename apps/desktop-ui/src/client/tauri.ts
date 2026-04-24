import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

import {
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
  TaskListItem,
  TestLlmProviderPayload,
  TestLlmProviderResponse,
  TaskLogBatchEvent,
  TaskItemStateChangedEvent,
  TaskRecoveryDetectedEvent,
  TaskSummaryUpdatedEvent,
  Unsubscribe,
} from "./types";

type EventName =
  | "task-item-state-changed"
  | "task-summary-updated"
  | "task-log-appended"
  | "task-recovery-detected";

const eventNames: EventName[] = [
  "task-item-state-changed",
  "task-summary-updated",
  "task-log-appended",
  "task-recovery-detected",
];

export function createTauriClient(): PaperdeskClient {
  return {
    createTask(payload: CreateTaskPayload): Promise<CreateTaskResponse> {
      return invoke("create_task", { payload });
    },
    startTask(taskId: string): Promise<void> {
      return invoke("start_task", { taskId });
    },
    stopTask(taskId: string): Promise<void> {
      return invoke("stop_task", { taskId });
    },
    retryItems(payload: RetryItemsPayload): Promise<void> {
      return invoke("retry_items", { payload });
    },
    listTasks(): Promise<TaskListItem[]> {
      return invoke("list_tasks");
    },
    getTaskDetail(taskId: string): Promise<TaskDetailResponse> {
      return invoke("get_task_detail", { taskId });
    },
    getTaskItems(
      taskId: string,
      filter: TaskFilter,
    ): Promise<GetTaskItemsResponse> {
      return invoke("get_task_items", { taskId, filter });
    },
    getTaskProviderAttempts(taskId: string): Promise<GetTaskProviderAttemptsResponse> {
      return invoke("get_task_provider_attempts", { taskId });
    },
    openTaskDir(taskId: string): Promise<string> {
      return invoke("open_task_dir", { taskId });
    },
    getSettings(): Promise<SettingsResponse> {
      return invoke("get_settings");
    },
    saveSettings(payload: SettingsPayload): Promise<SettingsResponse> {
      return invoke("save_settings", { payload });
    },
    testLlmProvider(
      payload: TestLlmProviderPayload,
    ): Promise<TestLlmProviderResponse> {
      return invoke("test_llm_provider", { payload });
    },
    async subscribe(listener: (event: PaperdeskEvent) => void): Promise<Unsubscribe> {
      const unlisten = await Promise.all(
        eventNames.map((eventName) =>
          listen(eventName, (event) => {
            switch (eventName) {
              case "task-item-state-changed":
                listener({
                  type: eventName,
                  payload: event.payload as TaskItemStateChangedEvent,
                });
                break;
              case "task-summary-updated":
                listener({
                  type: eventName,
                  payload: event.payload as TaskSummaryUpdatedEvent,
                });
                break;
              case "task-log-appended":
                listener({
                  type: eventName,
                  payload: event.payload as TaskLogBatchEvent,
                });
                break;
              case "task-recovery-detected":
                listener({
                  type: eventName,
                  payload: event.payload as TaskRecoveryDetectedEvent,
                });
                break;
            }
          }),
        ),
      );

      return async () => {
        await Promise.all(unlisten.map((dispose) => dispose()));
      };
    },
  };
}
