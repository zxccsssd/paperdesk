use crate::storage::json_mirror::replace_file;
use crate::storage::paths::TaskPaths;
use crate::storage::repository::TaskEventEnvelope;
use crate::{ContractError, FailureCode, FailureStage, TaskItemRecord};
use serde_json::Value;
use std::fs;

#[derive(Debug, Clone, Copy, Default)]
pub struct MirrorExporter;

impl MirrorExporter {
    pub fn write_events_log(
        &self,
        task_paths: &TaskPaths,
        events: &[TaskEventEnvelope],
    ) -> Result<(), ContractError> {
        if let Some(parent) = task_paths.events_log().parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }

        let mut lines = Vec::new();
        for event in events {
            let payload = serde_json::from_str::<Value>(&event.payload_json)
                .unwrap_or_else(|_| Value::String(event.payload_json.clone()));
            let line = serde_json::to_string(&serde_json::json!({
                "event_name": event.event_name,
                "task_id": event.task_id,
                "item_id": event.item_id,
                "occurred_at": event.occurred_at,
                "payload": payload
            }))
            .map_err(serde_error)?;
            lines.push(line);
        }

        fs::write(task_paths.events_log_tmp(), lines.join("\n")).map_err(io_error)?;
        replace_file(&task_paths.events_log_tmp(), &task_paths.events_log())?;
        Ok(())
    }

    pub fn write_failures_csv(
        &self,
        task_paths: &TaskPaths,
        items: &[TaskItemRecord],
    ) -> Result<(), ContractError> {
        if let Some(parent) = task_paths.failures_csv().parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }

        let mut lines = vec![
            "item_id,seq_no,normalized_doi,state,failure_stage,failure_code,failure_message,retry_count,next_retry_at".to_string(),
        ];
        for item in items.iter().filter(|item| {
            item.failure_code.is_some()
                || item.failure_message.is_some()
                || item.failure_stage.is_some()
        }) {
            lines.push(format!(
                "{},{},{},{},{},{},{},{},{}",
                csv(&item.item_id),
                item.seq_no,
                csv(&item.normalized_doi),
                csv(&serde_enum(&item.state)?),
                csv(&item
                    .failure_stage
                    .as_ref()
                    .map(serde_enum)
                    .transpose()?
                    .unwrap_or_default()),
                csv(&item
                    .failure_code
                    .as_ref()
                    .map(serde_enum)
                    .transpose()?
                    .unwrap_or_default()),
                csv(item.failure_message.as_deref().unwrap_or_default()),
                item.retry_count,
                csv(item.next_retry_at.as_deref().unwrap_or_default()),
            ));
        }

        fs::write(task_paths.failures_csv_tmp(), lines.join("\n")).map_err(io_error)?;
        replace_file(&task_paths.failures_csv_tmp(), &task_paths.failures_csv())?;
        Ok(())
    }
}

fn csv(value: &str) -> String {
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn serde_enum<T: serde::Serialize>(value: &T) -> Result<String, ContractError> {
    match serde_json::to_value(value).map_err(serde_error)? {
        Value::String(text) => Ok(text),
        other => serde_json::to_string(&other).map_err(serde_error),
    }
}

fn io_error(error: std::io::Error) -> ContractError {
    ContractError::new(
        FailureCode::MirrorWriteFailed,
        FailureStage::StorageMirror,
        format!("export io error: {error}"),
    )
}

fn serde_error(error: serde_json::Error) -> ContractError {
    ContractError::new(
        FailureCode::MirrorWriteFailed,
        FailureStage::StorageMirror,
        format!("export serialization error: {error}"),
    )
}
