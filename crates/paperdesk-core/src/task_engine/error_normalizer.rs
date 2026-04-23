use crate::{ContractError, DownloadResult, FailureStage};

pub fn normalize_download_result(result: &DownloadResult) -> Option<ContractError> {
    result.error_code.map(|code| {
        ContractError::new(
            code,
            FailureStage::PdfDownload,
            format!(
                "download failed with status {} for `{}`",
                result.http_status, result.final_url
            ),
        )
    })
}
