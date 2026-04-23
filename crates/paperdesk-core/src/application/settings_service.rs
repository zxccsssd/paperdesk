use super::{default_app_settings, AppRuntime};
use crate::config::normalize_provider_profile;
use crate::storage::repository::SettingsRepository;
use crate::{
    AppSettings, BackoffPolicy, LlmProviderConfig, RetryBackoffStrategy, RetryPolicy,
    SettingsApplicationService, SettingsPayload, SettingsResponse,
};

#[derive(Clone)]
pub struct RuntimeSettingsApplicationService {
    runtime: AppRuntime,
}

impl RuntimeSettingsApplicationService {
    pub fn new(runtime: AppRuntime) -> Self {
        Self { runtime }
    }
}

impl SettingsApplicationService for RuntimeSettingsApplicationService {
    fn get_settings(&self) -> Result<SettingsResponse, crate::ContractError> {
        Ok(SettingsResponse {
            settings: self
                .runtime
                .repository()
                .load_settings()?
                .unwrap_or_else(|| default_app_settings(self.runtime.workspace_root())),
        })
    }

    fn save_settings(
        &self,
        payload: SettingsPayload,
    ) -> Result<SettingsResponse, crate::ContractError> {
        let settings = map_settings_payload(payload);
        self.runtime.repository().save_settings(&settings)?;
        Ok(SettingsResponse { settings })
    }
}

fn map_settings_payload(payload: SettingsPayload) -> AppSettings {
    AppSettings {
        workspace_root: payload.workspace_root,
        tasks_root: payload.tasks_root,
        db_path: payload.db_path,
        metadata_concurrency_default: payload.metadata_concurrency_default.max(1),
        download_concurrency_default: payload.download_concurrency_default.max(1),
        metadata_timeout_secs: payload.metadata_timeout_secs.max(1),
        download_timeout_secs: payload.download_timeout_secs.max(1),
        retry_limit_default: payload.retry_limit_default.max(1),
        provider_profiles: payload
            .provider_profiles
            .into_iter()
            .map(|profile| {
                normalize_provider_profile(&crate::ProviderProfile {
                    provider_name: profile.provider_name,
                    enabled: profile.enabled,
                    contact_email: profile.contact_email,
                    api_key: profile.api_key,
                    base_url: profile.base_url,
                    max_concurrency: profile.max_concurrency.max(1),
                    min_request_interval_ms: profile.min_request_interval_ms,
                    retry_policy: RetryPolicy {
                        max_attempts: profile.max_attempts.max(1),
                        retryable_status_codes: Vec::new(),
                        retryable_error_kinds: Vec::new(),
                    },
                    backoff_policy: BackoffPolicy {
                        strategy: RetryBackoffStrategy::ExponentialJitter,
                        base_delay_ms: profile.base_delay_ms.max(1),
                        max_delay_ms: profile.max_delay_ms.max(profile.base_delay_ms.max(1)),
                    },
                    daily_budget: profile.daily_budget,
                    user_agent_suffix: profile.user_agent_suffix,
                })
            })
            .collect(),
        llm_provider_config: LlmProviderConfig {
            base_url: payload.llm_provider_config.base_url,
            api_key: payload.llm_provider_config.api_key,
            model_name: payload.llm_provider_config.model_name,
            timeout_secs: payload.llm_provider_config.timeout_secs.max(1),
            enabled: payload.llm_provider_config.enabled,
        },
    }
}
