use paperdesk_core::{ContractError, FailureCode, FailureStage};
use std::path::Path;
use std::process::Command;

pub fn open_directory(path: impl AsRef<Path>) -> Result<(), ContractError> {
    let path = path.as_ref();

    #[cfg(target_os = "windows")]
    {
        Command::new("explorer")
            .arg(path)
            .spawn()
            .map_err(process_error)?;
        Ok(())
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = path;
        Err(ContractError::new(
            FailureCode::InternalError,
            FailureStage::Unknown,
            "directory opening is only implemented for Windows in M5",
        ))
    }
}

fn process_error(error: std::io::Error) -> ContractError {
    ContractError::new(
        FailureCode::InternalError,
        FailureStage::Unknown,
        format!("failed to open task directory: {error}"),
    )
}
