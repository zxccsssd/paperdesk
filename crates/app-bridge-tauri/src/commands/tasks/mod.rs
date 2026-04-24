use crate::error::BridgeResult;
use crate::platform::{open_directory, PathArbiter};
use crate::state::BridgeState;
use paperdesk_core::{
    CreateTaskPayload, CreateTaskResponse, GetTaskItemsResponse, GetTaskProviderAttemptsResponse,
    PaperdeskCore, RetryItemsPayload, TaskDetailResponse, TaskFilter, TaskListItem,
};
use std::path::PathBuf;
use tauri::State;

#[tauri::command]
pub fn create_task(
    state: State<'_, BridgeState>,
    payload: CreateTaskPayload,
) -> BridgeResult<CreateTaskResponse> {
    run_create_task(state.facade(), payload)
}

#[tauri::command]
pub fn start_task(state: State<'_, BridgeState>, task_id: String) -> BridgeResult<()> {
    run_start_task(state.facade(), &task_id)
}

#[tauri::command]
pub fn stop_task(state: State<'_, BridgeState>, task_id: String) -> BridgeResult<()> {
    run_stop_task(state.facade(), &task_id)
}

#[tauri::command]
pub fn retry_items(state: State<'_, BridgeState>, payload: RetryItemsPayload) -> BridgeResult<()> {
    run_retry_items(state.facade(), payload)
}

#[tauri::command]
pub fn list_tasks(state: State<'_, BridgeState>) -> BridgeResult<Vec<TaskListItem>> {
    run_list_tasks(state.facade())
}

#[tauri::command]
pub fn get_task_detail(
    state: State<'_, BridgeState>,
    task_id: String,
) -> BridgeResult<TaskDetailResponse> {
    run_get_task_detail(state.facade(), &task_id)
}

#[tauri::command]
pub fn get_task_items(
    state: State<'_, BridgeState>,
    task_id: String,
    filter: TaskFilter,
) -> BridgeResult<GetTaskItemsResponse> {
    run_get_task_items(state.facade(), &task_id, filter)
}

#[tauri::command]
pub fn get_task_provider_attempts(
    state: State<'_, BridgeState>,
    task_id: String,
) -> BridgeResult<GetTaskProviderAttemptsResponse> {
    run_get_task_provider_attempts(state.facade(), &task_id)
}

#[tauri::command]
pub fn open_task_dir(state: State<'_, BridgeState>, task_id: String) -> BridgeResult<String> {
    run_open_task_dir(state.facade(), &task_id)
}

pub fn run_create_task(
    core: &impl PaperdeskCore,
    payload: CreateTaskPayload,
) -> BridgeResult<CreateTaskResponse> {
    core.create_task(payload)
}

pub fn run_start_task(core: &impl PaperdeskCore, task_id: &str) -> BridgeResult<()> {
    core.start_task(task_id)
}

pub fn run_stop_task(core: &impl PaperdeskCore, task_id: &str) -> BridgeResult<()> {
    core.stop_task(task_id)
}

pub fn run_retry_items(core: &impl PaperdeskCore, payload: RetryItemsPayload) -> BridgeResult<()> {
    core.retry_items(&payload.task_id, payload.item_ids)
}

pub fn run_list_tasks(core: &impl PaperdeskCore) -> BridgeResult<Vec<TaskListItem>> {
    core.list_tasks()
}

pub fn run_get_task_detail(
    core: &impl PaperdeskCore,
    task_id: &str,
) -> BridgeResult<TaskDetailResponse> {
    core.get_task_detail(task_id)
}

pub fn run_get_task_items(
    core: &impl PaperdeskCore,
    task_id: &str,
    filter: TaskFilter,
) -> BridgeResult<GetTaskItemsResponse> {
    core.get_task_items(task_id, filter)
}

pub fn run_get_task_provider_attempts(
    core: &impl PaperdeskCore,
    task_id: &str,
) -> BridgeResult<GetTaskProviderAttemptsResponse> {
    core.get_task_provider_attempts(task_id)
}

pub fn run_open_task_dir(core: &impl PaperdeskCore, task_id: &str) -> BridgeResult<String> {
    let detail = core.get_task_detail(task_id)?;
    let settings = core.get_settings()?;
    let task_dir = PathArbiter::ensure_task_dir(
        PathBuf::from(&detail.task.task_dir),
        PathBuf::from(&settings.settings.tasks_root),
    )?;
    open_directory(&task_dir)?;
    Ok(task_dir.to_string_lossy().into_owned())
}
