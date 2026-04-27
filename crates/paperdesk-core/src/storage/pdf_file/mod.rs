use crate::{ContractError, FailureCode, FailureStage};
use std::fs;
use std::path::{Path, PathBuf};

const BODY_PREFIX_SNIFF_BYTES: usize = 4096;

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
    if bytes.starts_with(b"%PDF-") {
        return Ok(());
    }

    let prefix_kind = body_prefix_kind(bytes, None);
    if prefix_kind == "site_challenge" {
        return Err(ContractError::new(
            FailureCode::PdfInvalidContent,
            FailureStage::PdfDownload,
            "site security challenge page detected instead of a PDF payload",
        ));
    }

    if looks_like_html_login_or_forbidden_kind(prefix_kind, None) {
        return Err(ContractError::new(
            FailureCode::PdfInvalidContent,
            FailureStage::PdfDownload,
            "html/login/403 page detected instead of a PDF payload",
        ));
    }

    Err(ContractError::new(
        FailureCode::PdfInvalidContent,
        FailureStage::PdfDownload,
        "missing PDF magic bytes",
    ))
}

pub fn validate_pdf_response(
    bytes: &[u8],
    http_status: u16,
    mime_type: Option<&str>,
) -> Result<(), ContractError> {
    if bytes.starts_with(b"%PDF-") {
        return Ok(());
    }

    let prefix_kind = body_prefix_kind(bytes, mime_type);
    if prefix_kind == "site_challenge" {
        return Err(ContractError::new(
            FailureCode::PdfInvalidContent,
            FailureStage::PdfDownload,
            "site security challenge page detected instead of a PDF payload",
        ));
    }

    if looks_like_html_login_or_forbidden_kind(prefix_kind, Some(http_status)) {
        return Err(ContractError::new(
            FailureCode::PdfInvalidContent,
            FailureStage::PdfDownload,
            "html/login/403 page detected instead of a PDF payload",
        ));
    }

    Err(ContractError::new(
        FailureCode::PdfInvalidContent,
        FailureStage::PdfDownload,
        "missing PDF magic bytes",
    ))
}

pub fn body_prefix_kind(bytes: &[u8], mime_type: Option<&str>) -> &'static str {
    if bytes.starts_with(b"%PDF-") {
        return "pdf";
    }
    if bytes.is_empty() {
        return "empty";
    }

    let prefix = response_prefix(bytes);
    let trimmed = prefix.trim_start();
    if is_site_challenge_prefix(&prefix) {
        return "site_challenge";
    }
    if is_html_content_type(mime_type)
        || trimmed.starts_with("<!doctype html")
        || trimmed.starts_with("<html")
        || prefix.contains("<html")
    {
        return "html";
    }
    if prefix.contains("login") {
        return "login";
    }
    if prefix.contains("403") {
        return "forbidden";
    }

    "unknown"
}

fn looks_like_html_login_or_forbidden_kind(prefix_kind: &str, http_status: Option<u16>) -> bool {
    matches!(http_status, Some(401 | 403)) || matches!(prefix_kind, "html" | "login" | "forbidden")
}

fn response_prefix(bytes: &[u8]) -> String {
    let end = bytes.len().min(BODY_PREFIX_SNIFF_BYTES);
    String::from_utf8_lossy(&bytes[..end]).to_ascii_lowercase()
}

fn is_site_challenge_prefix(prefix: &str) -> bool {
    prefix.contains("pow_challenge")
        || prefix.contains("preparing to download")
        || prefix.contains("making sure you're not a bot")
        || prefix.contains("making sure you&#39;re not a bot")
        || prefix.contains("checking your browser")
        || prefix.contains("captcha")
        || prefix.contains("recaptcha")
        || prefix.contains("security verification")
        || prefix.contains("\u{5b89}\u{5168}\u{9a8c}\u{8bc1}")
        || prefix
            .contains("\u{9a8c}\u{8bc1}\u{60a8}\u{4e0d}\u{662f}\u{81ea}\u{52a8}\u{7a0b}\u{5e8f}")
        || prefix.contains("\u{81ea}\u{52a8}\u{7a0b}\u{5e8f}")
        || prefix.contains("not a robot")
}

fn is_html_content_type(mime_type: Option<&str>) -> bool {
    mime_type
        .map(|value| {
            let lowered = value.to_ascii_lowercase();
            lowered.contains("text/html") || lowered.contains("application/xhtml+xml")
        })
        .unwrap_or(false)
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
