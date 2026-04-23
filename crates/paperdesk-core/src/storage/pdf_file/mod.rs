use crate::{ContractError, FailureCode, FailureStage};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, Default)]
pub struct PdfFileManager;

impl PdfFileManager {
    pub fn stage_pdf_download(&self, part_path: &Path, bytes: &[u8]) -> Result<(), ContractError> {
        if let Some(parent) = part_path.parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }
        fs::write(part_path, bytes).map_err(io_error)?;
        if let Err(error) = validate_pdf_bytes(bytes) {
            let _ = fs::remove_file(part_path);
            return Err(error);
        }
        Ok(())
    }

    pub fn write_pdf_atomically(&self, target: &Path, bytes: &[u8]) -> Result<(), ContractError> {
        let part_path = append_suffix(target, ".part");
        self.stage_pdf_download(&part_path, bytes)?;
        replace_file(&part_path, target)?;
        Ok(())
    }

    pub fn commit_staged_pdf(
        &self,
        staged_path: &Path,
        target: &Path,
    ) -> Result<(), ContractError> {
        let bytes = fs::read(staged_path).map_err(io_error)?;
        validate_pdf_bytes(&bytes)?;
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent).map_err(io_error)?;
        }
        replace_file(staged_path, target)?;
        Ok(())
    }

    pub fn cleanup_incomplete(&self, root: &Path) -> Result<Vec<PathBuf>, ContractError> {
        let mut cleaned = Vec::new();
        if !root.exists() {
            return Ok(cleaned);
        }
        walk_and_cleanup(root, &mut cleaned)?;
        Ok(cleaned)
    }
}

pub fn validate_pdf_bytes(bytes: &[u8]) -> Result<(), ContractError> {
    let prefix = String::from_utf8_lossy(bytes).to_ascii_lowercase();
    if prefix.starts_with("<html") || prefix.contains("login") || prefix.contains("403") {
        return Err(ContractError::new(
            FailureCode::PdfInvalidContent,
            FailureStage::PdfDownload,
            "html/login/403 page detected instead of a PDF payload",
        ));
    }
    if !bytes.starts_with(b"%PDF-") {
        return Err(ContractError::new(
            FailureCode::PdfInvalidContent,
            FailureStage::PdfDownload,
            "missing PDF magic bytes",
        ));
    }
    Ok(())
}

fn walk_and_cleanup(root: &Path, cleaned: &mut Vec<PathBuf>) -> Result<(), ContractError> {
    for entry in fs::read_dir(root).map_err(io_error)? {
        let entry = entry.map_err(io_error)?;
        let path = entry.path();
        if path.is_dir() {
            walk_and_cleanup(&path, cleaned)?;
        } else if path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.ends_with(".tmp") || name.ends_with(".part"))
            .unwrap_or(false)
        {
            fs::remove_file(&path).map_err(io_error)?;
            cleaned.push(path);
        }
    }
    Ok(())
}

fn append_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut owned = path.as_os_str().to_os_string();
    owned.push(suffix);
    PathBuf::from(owned)
}

fn replace_file(from: &Path, to: &Path) -> Result<(), ContractError> {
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
        format!("pdf file io error: {error}"),
    )
}
