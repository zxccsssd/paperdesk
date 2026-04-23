use paperdesk_core::application::EventSink;
use paperdesk_core::event_bus::CoreEvent;
use paperdesk_core::{ContractError, FailureCode, FailureStage};
use tauri::{AppHandle, Emitter, Runtime};

#[derive(Clone)]
pub struct TauriEventSink<R: Runtime> {
    app_handle: AppHandle<R>,
}

impl<R: Runtime> TauriEventSink<R> {
    pub fn new(app_handle: AppHandle<R>) -> Self {
        Self { app_handle }
    }
}

impl<R: Runtime> EventSink for TauriEventSink<R> {
    fn publish(&self, event: &CoreEvent) -> Result<(), ContractError> {
        match event {
            CoreEvent::TaskItemStateChanged(payload) => self
                .app_handle
                .emit("task-item-state-changed", payload)
                .map_err(emit_error)?,
            CoreEvent::TaskSummaryUpdated(payload) => self
                .app_handle
                .emit("task-summary-updated", payload)
                .map_err(emit_error)?,
            CoreEvent::TaskLogBatch(payload) => self
                .app_handle
                .emit("task-log-appended", payload)
                .map_err(emit_error)?,
            CoreEvent::TaskRecoveryDetected(payload) => self
                .app_handle
                .emit("task-recovery-detected", payload)
                .map_err(emit_error)?,
        }

        Ok(())
    }
}

fn emit_error(error: tauri::Error) -> ContractError {
    ContractError::new(
        FailureCode::InternalError,
        FailureStage::Unknown,
        format!("failed to emit tauri event: {error}"),
    )
}
