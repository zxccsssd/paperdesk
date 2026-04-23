use crate::{config::normalize_provider_profile, FailureCode, ProviderProfile, RetryPolicy};
use serde_json::Value;

pub fn normalize_profile(profile: &ProviderProfile) -> ProviderProfile {
    normalize_provider_profile(profile)
}

pub fn is_retryable(
    policy: &RetryPolicy,
    http_status: Option<u16>,
    error_code: FailureCode,
) -> bool {
    if let Some(status) = http_status {
        if policy.retryable_status_codes.contains(&status) {
            return true;
        }
    }

    let error_name = failure_code_name(error_code);
    policy
        .retryable_error_kinds
        .iter()
        .any(|kind| kind.eq_ignore_ascii_case(&error_name))
}

pub fn failure_code_name(code: FailureCode) -> String {
    match serde_json::to_value(code).unwrap_or(Value::Null) {
        Value::String(text) => text,
        _ => "internal_error".to_string(),
    }
}
