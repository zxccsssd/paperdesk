use crate::{BackoffPolicy, RetryBackoffStrategy, RetryPolicy};

pub fn default_retry_policy(provider_name: &str) -> RetryPolicy {
    let retryable_status_codes = match provider_name.trim().to_ascii_lowercase().as_str() {
        "crossref" | "openalex" | "unpaywall" | "arxiv" => {
            vec![408, 409, 425, 429, 500, 502, 503, 504]
        }
        _ => vec![408, 425, 429, 500, 502, 503, 504],
    };

    RetryPolicy {
        max_attempts: 2,
        retryable_status_codes,
        retryable_error_kinds: vec![
            "download_interrupted".to_string(),
            "internal_error".to_string(),
            "mirror_write_failed".to_string(),
        ],
    }
}

pub fn default_backoff_policy() -> BackoffPolicy {
    BackoffPolicy {
        strategy: RetryBackoffStrategy::ExponentialJitter,
        base_delay_ms: 200,
        max_delay_ms: 2_000,
    }
}

pub fn normalize_retry_policy(provider_name: &str, policy: &RetryPolicy) -> RetryPolicy {
    let defaults = default_retry_policy(provider_name);

    RetryPolicy {
        max_attempts: policy.max_attempts.max(1),
        retryable_status_codes: if policy.retryable_status_codes.is_empty() {
            defaults.retryable_status_codes
        } else {
            policy.retryable_status_codes.clone()
        },
        retryable_error_kinds: if policy.retryable_error_kinds.is_empty() {
            defaults.retryable_error_kinds
        } else {
            policy.retryable_error_kinds.clone()
        },
    }
}

pub fn normalize_backoff_policy(policy: &BackoffPolicy) -> BackoffPolicy {
    let defaults = default_backoff_policy();
    let base_delay_ms = if policy.base_delay_ms == 0 {
        defaults.base_delay_ms
    } else {
        policy.base_delay_ms
    };
    let max_delay_ms = if policy.max_delay_ms < base_delay_ms {
        base_delay_ms
    } else {
        policy.max_delay_ms
    };

    BackoffPolicy {
        strategy: RetryBackoffStrategy::ExponentialJitter,
        base_delay_ms,
        max_delay_ms,
    }
}
