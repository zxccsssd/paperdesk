import { PaperdeskEvent, TaskDetailResponse } from "../../client/types";
import {
  projectTaskEvent,
  TaskDetailViewState,
} from "./event_projector";

export type TaskDetailAction =
  | { type: "detail_loaded"; payload: TaskDetailResponse }
  | { type: "event_received"; payload: PaperdeskEvent }
  | { type: "reset" };

export const initialTaskDetailState: TaskDetailViewState = {
  detail: null,
  logs: [],
  recovery: [],
};

export function taskDetailReducer(
  state: TaskDetailViewState,
  action: TaskDetailAction,
): TaskDetailViewState {
  switch (action.type) {
    case "detail_loaded":
      return {
        detail: action.payload,
        logs: [],
        recovery: [],
      };
    case "event_received":
      return projectTaskEvent(state, action.payload);
    case "reset":
      return initialTaskDetailState;
  }
}
