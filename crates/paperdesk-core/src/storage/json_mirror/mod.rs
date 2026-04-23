use crate::{ContractError, FailureCode, FailureStage};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default)]
pub struct JsonMirrorWriter;

impl JsonMirrorWriter {
    pub fn write_json<T: Serialize>(&self, target: &Path, value: &T) -> Result<(), ContractError> {
        let payload = serde_json::to_vec_pretty(value).map_err(serde_error)?;
        self.write_json_bytes(target, &payload)
    }

    pub fn write_json_value(&self, target: &Path, value: &Value) -> Result<(), ContractError> {
        let payload = serde_json::to_vec_pretty(value).map_err(serde_error)?;
        self.write_json_bytes(target, &payload)
    }

    pub fn write_json_bytes(&self, target: &Path, payload: &[u8]) -> Result<(), ContractError> {
        let tmp_path = append_suffix(target, ".tmp");
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }
        fs::write(&tmp_path, payload).map_err(io_error)?;
        serde_json::from_slice::<Value>(payload).map_err(serde_error)?;
        replace_file(&tmp_path, target)?;
        Ok(())
    }
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut owned = path.as_os_str().to_os_string();
    owned.push(suffix);
    PathBuf::from(owned)
}

pub(crate) fn replace_file(from: &Path, to: &Path) -> Result<(), ContractError> {
    if to.exists() {
        fs::remove_file(to).map_err(io_error)?;
    }
    fs::rename(from, to).map_err(io_error)?;
    Ok(())
}

fn io_error(error: std::io::Error) -> ContractError {
    ContractError::new(
        FailureCode::MirrorWriteFailed,
        FailureStage::StorageMirror,
        format!("json mirror io error: {error}"),
    )
}

fn serde_error(error: serde_json::Error) -> ContractError {
    ContractError::new(
        FailureCode::MirrorWriteFailed,
        FailureStage::StorageMirror,
        format!("json mirror validation error: {error}"),
    )
}
