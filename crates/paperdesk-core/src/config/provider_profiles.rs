use super::{
    default_backoff_policy, default_retry_policy, normalize_backoff_policy, normalize_retry_policy,
};
use crate::{
    AppSettings, BackoffPolicy, ContractError, FailureCode, FailureStage, ProviderProfile,
    RetryPolicy,
};

pub fn normalize_provider_profiles(settings: &AppSettings) -> Vec<ProviderProfile> {
    settings
        .provider_profiles
        .iter()
        .map(normalize_provider_profile)
        .collect()
}

pub fn normalize_provider_profile(profile: &ProviderProfile) -> ProviderProfile {
    let provider_name = profile.provider_name.trim().to_ascii_lowercase();

    ProviderProfile {
        provider_name: provider_name.clone(),
        enabled: profile.enabled,
        contact_email: profile.contact_email.clone(),
        api_key: profile.api_key.clone(),
        base_url: profile.base_url.trim().trim_end_matches('/').to_string(),
        max_concurrency: profile.max_concurrency.max(1),
        min_request_interval_ms: profile.min_request_interval_ms,
        retry_policy: normalized_retry_policy(&provider_name, &profile.retry_policy),
        backoff_policy: normalized_backoff_policy(&profile.backoff_policy),
        daily_budget: profile.daily_budget,
        user_agent_suffix: profile.user_agent_suffix.clone(),
    }
}

pub fn provider_profile(
    settings: &AppSettings,
    provider_name: &str,
) -> Result<ProviderProfile, ContractError> {
    let provider_name = provider_name.trim().to_ascii_lowercase();
    settings
        .provider_profiles
        .iter()
        .find(|profile| {
            profile
                .provider_name
                .trim()
                .eq_ignore_ascii_case(&provider_name)
        })
        .map(normalize_provider_profile)
        .ok_or_else(|| {
            ContractError::new(
                FailureCode::InternalError,
                FailureStage::Unknown,
                format!("missing provider profile `{provider_name}`"),
            )
        })
}

pub fn normalized_retry_policy(provider_name: &str, policy: &RetryPolicy) -> RetryPolicy {
    normalize_retry_policy(provider_name, policy)
}

pub fn normalized_backoff_policy(policy: &BackoffPolicy) -> BackoffPolicy {
    normalize_backoff_policy(policy)
}

pub fn fallback_retry_policy(provider_name: &str) -> RetryPolicy {
    default_retry_policy(provider_name)
}

pub fn fallback_backoff_policy() -> BackoffPolicy {
    default_backoff_policy()
}
