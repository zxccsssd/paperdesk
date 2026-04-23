use paperdesk_core::{ContractError, FailureCode, FailureStage};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default)]
pub struct PathArbiter;

impl PathArbiter {
    pub fn ensure_task_dir(
        task_dir: impl AsRef<Path>,
        tasks_root: impl AsRef<Path>,
    ) -> Result<PathBuf, ContractError> {
        let task_dir = canonicalize_best_effort(task_dir.as_ref())?;
        let tasks_root = canonicalize_best_effort(tasks_root.as_ref())?;

        if task_dir.starts_with(&tasks_root) {
            Ok(task_dir)
        } else {
            Err(ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!(
                    "refused to open task directory outside managed root: `{}` is not under `{}`",
                    task_dir.display(),
                    tasks_root.display()
                ),
            ))
        }
    }
}

fn canonicalize_best_effort(path: &Path) -> Result<PathBuf, ContractError> {
    if path.exists() {
        path.canonicalize().map_err(io_error)
    } else if path.is_absolute() {
        Ok(path.to_path_buf())
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .map_err(io_error)
    }
}

fn io_error(error: std::io::Error) -> ContractError {
    ContractError::new(
        FailureCode::MirrorWriteFailed,
        FailureStage::StorageMirror,
        format!("filesystem error: {error}"),
    )
}
