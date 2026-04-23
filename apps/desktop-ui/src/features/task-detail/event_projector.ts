import {
  PaperdeskEvent,
  TaskDetailResponse,
  TaskLogEntry,
  TaskRecoveryDetectedEvent,
} from "../../client/types";

export interface TaskDetailViewState {
  detail: TaskDetailResponse | null;
  logs: TaskLogEntry[];
  recovery: TaskRecoveryDetectedEvent[];
}

export function projectTaskEvent(
  state: TaskDetailViewState,
  event: PaperdeskEvent,
): TaskDetailViewState {
  if (!state.detail || state.detail.task.task_id !== event.payload.task_id) {
    return state;
  }

  switch (event.type) {
    case "task-item-state-changed":
      return {
        ...state,
        detail: {
          ...state.detail,
          items: state.detail.items.map((item) =>
            item.item_id === event.payload.item_id
              ? {
                  ...item,
                  state: event.payload.current_state,
                  failure_message:
                    event.payload.current_state === "failed" ||
                    event.payload.current_state === "partial_success"
                      ? event.payload.message ?? item.failure_message
                      : item.failure_message,
                }
              : item,
          ),
        },
      };
    case "task-summary-updated":
      return {
        ...state,
        detail: {
          ...state.detail,
          task: {
            ...state.detail.task,
            summary_snapshot: event.payload.summary,
            updated_at: event.payload.occurred_at,
          },
        },
      };
    case "task-log-appended":
      return {
        ...state,
        logs: [...state.logs, ...event.payload.entries],
      };
    case "task-recovery-detected":
      return {
        ...state,
        recovery: [...state.recovery, event.payload],
      };
  }
}
