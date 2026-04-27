use crate::common::{build_user_agent, effective_url, header_value, sha256_hex};
use paperdesk_core::storage::pdf_file::{body_prefix_kind, validate_pdf_response, PdfFileManager};
use paperdesk_core::{
    ContractError, DownloadFailureDiagnostic, DownloadResult, FailureCode, FailureStage,
    HttpRequest, HttpResponse, HttpTransport, PdfDownloadOutcome, PdfDownloadQuery,
    PdfDownloadService, ProviderFailure, ProviderKind, ProviderProfile, ProviderRunContext,
    ProviderRunError, ProviderRunSuccess, ProviderRunner,
};
use std::path::Path;

pub struct HttpPdfDownloader<T> {
    transport: T,
    runner: ProviderRunner,
    pdf_manager: PdfFileManager,
}

impl<T> HttpPdfDownloader<T>
where
    T: HttpTransport + Send + Sync,
{
    pub fn new(transport: T, profile: ProviderProfile) -> Self {
        Self {
            transport,
            runner: ProviderRunner::new(profile),
            pdf_manager: PdfFileManager,
        }
    }
}

impl<T> PdfDownloadService for HttpPdfDownloader<T>
where
    T: HttpTransport + Send + Sync,
{
    fn download_pdf(&self, query: PdfDownloadQuery) -> Result<PdfDownloadOutcome, ProviderFailure> {
        let user_agent = build_user_agent(self.runner.profile(), "paperdesk-downloader");
        let context = ProviderRunContext {
            provider_name: self.runner.profile().provider_name.clone(),
            provider_kind: ProviderKind::PdfDownloader,
            stage: "download_pdf".to_string(),
            failure_stage: FailureStage::PdfDownload,
            request_key: query.url.clone(),
            budget_cost: 1,
        };

        let (result, audits) = self.runner.execute(context, |attempt_no| {
            let _ = attempt_no;
            let response = self
                .transport
                .execute(HttpRequest {
                    method: "GET".to_string(),
                    url: query.url.clone(),
                    headers: vec![
                        (
                            "Accept".to_string(),
                            "application/pdf,application/octet-stream;q=0.9,*/*;q=0.8".to_string(),
                        ),
                        ("User-Agent".to_string(), user_agent.clone()),
                    ],
                })
                .map_err(|error| ProviderRunError::new(error, None, "transport_error", 1))?;

            let final_url = effective_url(&response, &query.url);
            let mime_type = header_value(&response, "content-type");
            let diagnostic =
                download_diagnostic(&final_url, response.status, mime_type.as_deref(), &response);
            if response.status == 403 {
                let message = if diagnostic.body_prefix_kind == "site_challenge" {
                    format!("site security challenge when downloading `{}`", query.url)
                } else {
                    format!("forbidden when downloading `{}`", query.url)
                };
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::PdfForbidden,
                        FailureStage::PdfDownload,
                        message,
                    ),
                    Some(403),
                    "forbidden",
                    1,
                )
                .with_download_diagnostic(diagnostic));
            }
            if response.status >= 400 {
                return Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::DownloadInterrupted,
                        FailureStage::PdfDownload,
                        format!("download failed with HTTP {}", response.status),
                    ),
                    Some(response.status),
                    "http_error",
                    1,
                )
                .with_download_diagnostic(diagnostic));
            }

            validate_pdf_response(&response.body_bytes, response.status, mime_type.as_deref())
                .map_err(|error| {
                    ProviderRunError::new(error, Some(response.status), "invalid_content", 1)
                        .with_download_diagnostic(diagnostic.clone())
                })?;

            self.pdf_manager
                .stage_pdf_download(Path::new(&query.temp_path), &response.body_bytes)
                .map_err(|error| {
                    let result_status = match error.code {
                        FailureCode::PdfInvalidContent => "invalid_content",
                        _ => "write_error",
                    };
                    ProviderRunError::new(error, Some(response.status), result_status, 1)
                        .with_download_diagnostic(diagnostic.clone())
                })?;

            let mime_type = mime_type.unwrap_or_else(|| "application/pdf".to_string());

            Ok(ProviderRunSuccess::ok(
                DownloadResult {
                    final_url,
                    http_status: response.status,
                    mime_type,
                    file_size: response.body_bytes.len() as u64,
                    sha256: sha256_hex(&response.body_bytes),
                    saved_path: query.temp_path.clone(),
                    validated_as_pdf: true,
                    error_code: None,
                },
                Some(response.status),
                1,
            ))
        })?;

        Ok(PdfDownloadOutcome {
            staged_pdf_path: Some(result.saved_path.clone()),
            result,
            audits,
        })
    }
}

fn download_diagnostic(
    final_url: &str,
    http_status: u16,
    mime_type: Option<&str>,
    response: &HttpResponse,
) -> DownloadFailureDiagnostic {
    DownloadFailureDiagnostic {
        final_url: final_url.to_string(),
        http_status,
        mime_type: mime_type.unwrap_or("application/octet-stream").to_string(),
        body_prefix_kind: body_prefix_kind(&response.body_bytes, mime_type).to_string(),
    }
}
