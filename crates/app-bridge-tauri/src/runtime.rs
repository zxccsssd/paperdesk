use paperdesk_core::application::{fixed_repository_db_path, AppRuntime, TaskExecutor};
use paperdesk_core::config::provider_profile;
use paperdesk_core::metadata_service::{
    should_fallback_after_primary_not_found_or_retryable_supplement_error,
    ConditionalMetadataFallback, FixedMetadataOrchestrator,
};
use paperdesk_core::oa_locator_service::{ConditionalPrimaryOALocator, FixedOALocator};
use paperdesk_core::provider_traits::{
    HttpTransport, LlmInvokeRequest, LlmInvokeResponse, LlmProvider,
};
use paperdesk_core::storage::repository::SqliteRepository;
use paperdesk_core::task_engine::{
    ExecuteTaskRequest, TaskEngine, TaskExecutionArtifacts, TaskExecutionReport,
};
use paperdesk_core::{
    AppSettings, ContractError, FailureCode, FailureStage, HealthCheckResult, HttpRequest,
    LlmProviderConfig,
};
use provider_http::{
    common::is_supported_arxiv_doi, ArxivMetadataProvider, ArxivOALocator,
    CrossrefMetadataProvider, HttpPdfDownloader, OpenAlexMetadataProvider, OpenAlexOALocator,
    ShellHttpTransport, UnpaywallOALocator,
};
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Runtime};

use crate::events::TauriEventSink;

#[derive(Debug, Clone, Copy, Default)]
pub struct RealTaskExecutor;

impl TaskExecutor for RealTaskExecutor {
    fn execute_task(
        &self,
        settings: AppSettings,
        request: ExecuteTaskRequest,
    ) -> Result<(TaskExecutionReport, TaskExecutionArtifacts), ContractError> {
        let transport = ShellHttpTransport;
        let metadata_primary = FixedMetadataOrchestrator::new(
            CrossrefMetadataProvider::new(transport, provider_profile(&settings, "crossref")?),
            OpenAlexMetadataProvider::new(transport, provider_profile(&settings, "openalex")?),
        );
        let metadata = ConditionalMetadataFallback::new(
            metadata_primary,
            ArxivMetadataProvider::new(transport, provider_profile(&settings, "arxiv")?),
            should_use_arxiv_metadata_fallback,
        );
        let oa_fallback = FixedOALocator::new(
            UnpaywallOALocator::new(transport, provider_profile(&settings, "unpaywall")?),
            OpenAlexOALocator::new(transport, provider_profile(&settings, "openalex")?),
        );
        let oa_locator = ConditionalPrimaryOALocator::new(
            ArxivOALocator::new(provider_profile(&settings, "arxiv")?),
            oa_fallback,
            |query: &paperdesk_core::OALocateQuery| is_supported_arxiv_doi(&query.normalized_doi),
        );
        let downloader =
            HttpPdfDownloader::new(transport, provider_profile(&settings, "openalex")?);

        TaskEngine::new(metadata, oa_locator, downloader).execute_with_artifacts(request)
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct OpenAiCompatibleLlmProvider;

impl LlmProvider for OpenAiCompatibleLlmProvider {
    fn health_check(&self, config: LlmProviderConfig) -> Result<HealthCheckResult, ContractError> {
        let transport = ShellHttpTransport;
        let url = models_url(&config.base_url);
        let response = transport.execute(HttpRequest {
            method: "GET".to_string(),
            url,
            headers: build_headers(&config),
        });

        match response {
            Ok(response) if response.status < 400 => Ok(HealthCheckResult {
                ok: true,
                provider_name: "openai-compatible".to_string(),
                checked_at: paperdesk_core::iso8601_utc_from_epoch_ms(
                    paperdesk_core::current_epoch_ms(),
                ),
                message: format!("health check succeeded with HTTP {}", response.status),
            }),
            Ok(response) => Ok(HealthCheckResult {
                ok: false,
                provider_name: "openai-compatible".to_string(),
                checked_at: paperdesk_core::iso8601_utc_from_epoch_ms(
                    paperdesk_core::current_epoch_ms(),
                ),
                message: format!("health check failed with HTTP {}", response.status),
            }),
            Err(error) => Ok(HealthCheckResult {
                ok: false,
                provider_name: "openai-compatible".to_string(),
                checked_at: paperdesk_core::iso8601_utc_from_epoch_ms(
                    paperdesk_core::current_epoch_ms(),
                ),
                message: error.message,
            }),
        }
    }

    fn invoke(&self, _request: LlmInvokeRequest) -> Result<LlmInvokeResponse, ContractError> {
        Err(ContractError::new(
            FailureCode::InternalError,
            FailureStage::Unknown,
            "openai-compatible invoke is not implemented in M5",
        ))
    }
}

pub fn build_runtime<R: Runtime>(
    app_handle: AppHandle<R>,
    workspace_root: PathBuf,
) -> Result<AppRuntime, ContractError> {
    AppRuntime::new(
        workspace_root.clone(),
        SqliteRepository::new(fixed_repository_db_path(&workspace_root)),
        Arc::new(RealTaskExecutor),
        Arc::new(OpenAiCompatibleLlmProvider),
        Arc::new(TauriEventSink::new(app_handle)),
    )
}

fn build_headers(config: &LlmProviderConfig) -> Vec<(String, String)> {
    let mut headers = vec![("Accept".to_string(), "application/json".to_string())];
    if let Some(api_key) = config.api_key.as_deref() {
        if !api_key.trim().is_empty() {
            headers.push((
                "Authorization".to_string(),
                format!("Bearer {}", api_key.trim()),
            ));
        }
    }
    headers
}

fn models_url(base_url: &str) -> String {
    let trimmed = base_url.trim().trim_end_matches('/');
    if trimmed.ends_with("/models") {
        trimmed.to_string()
    } else {
        format!("{trimmed}/models")
    }
}

fn should_use_arxiv_metadata_fallback(
    query: &paperdesk_core::MetadataQuery,
    failure: &paperdesk_core::ProviderFailure,
) -> bool {
    is_supported_arxiv_doi(&query.normalized_doi)
        && should_fallback_after_primary_not_found_or_retryable_supplement_error(
            failure, "crossref", "openalex",
        )
}
