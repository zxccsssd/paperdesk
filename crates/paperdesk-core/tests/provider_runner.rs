use paperdesk_core::{
    BackoffPolicy, ContractError, FailureCode, FailureStage, ProviderKind, ProviderProfile,
    ProviderRunContext, ProviderRunError, ProviderRunSuccess, ProviderRunner, RetryBackoffStrategy,
    RetryPolicy,
};
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

fn profile(name: &str) -> ProviderProfile {
    ProviderProfile {
        provider_name: name.to_string(),
        enabled: true,
        contact_email: Some("runner@example.com".to_string()),
        api_key: None,
        base_url: "https://example.test".to_string(),
        max_concurrency: 1,
        min_request_interval_ms: 0,
        retry_policy: RetryPolicy {
            max_attempts: 2,
            retryable_status_codes: vec![503],
            retryable_error_kinds: vec!["internal_error".to_string()],
        },
        backoff_policy: BackoffPolicy {
            strategy: RetryBackoffStrategy::ExponentialJitter,
            base_delay_ms: 1,
            max_delay_ms: 4,
        },
        daily_budget: Some(8),
        user_agent_suffix: Some("paperdesk-tests".to_string()),
    }
}

fn context() -> ProviderRunContext {
    ProviderRunContext {
        provider_name: "runner".to_string(),
        provider_kind: ProviderKind::Metadata,
        stage: "resolve_metadata".to_string(),
        failure_stage: FailureStage::MetadataResolution,
        request_key: "10.1000/test".to_string(),
        budget_cost: 1,
    }
}

#[test]
fn provider_runner_retries_then_succeeds() {
    let runner = ProviderRunner::new(profile("runner"));
    let attempts = AtomicU8::new(0);

    let (value, audits) = runner
        .execute(context(), |_| {
            let attempt_no = attempts.fetch_add(1, Ordering::SeqCst) + 1;
            if attempt_no == 1 {
                Err(ProviderRunError::new(
                    ContractError::new(
                        FailureCode::InternalError,
                        FailureStage::MetadataResolution,
                        "temporary upstream failure",
                    ),
                    Some(503),
                    "http_error",
                    1,
                ))
            } else {
                Ok(ProviderRunSuccess::ok("ok", Some(200), 1))
            }
        })
        .expect("runner should retry and eventually succeed");

    assert_eq!(value, "ok");
    assert_eq!(audits.len(), 2);
    assert_eq!(audits[0].attempt_no, 1);
    assert_eq!(audits[1].attempt_no, 2);
    assert_eq!(audits[0].http_status, Some(503));
    assert_eq!(audits[1].http_status, Some(200));
}

#[test]
fn provider_runner_respects_max_concurrency() {
    let runner = Arc::new(ProviderRunner::new(profile("runner")));
    let active = Arc::new(AtomicUsize::new(0));
    let peak = Arc::new(AtomicUsize::new(0));

    let handles = (0..2)
        .map(|_| {
            let runner = runner.clone();
            let active = active.clone();
            let peak = peak.clone();
            thread::spawn(move || {
                runner
                    .execute(context(), |_| {
                        let current = active.fetch_add(1, Ordering::SeqCst) + 1;
                        update_peak(&peak, current);
                        thread::sleep(Duration::from_millis(30));
                        active.fetch_sub(1, Ordering::SeqCst);
                        Ok(ProviderRunSuccess::ok((), Some(200), 1))
                    })
                    .expect("concurrency-limited run should still complete");
            })
        })
        .collect::<Vec<_>>();

    for handle in handles {
        handle.join().expect("thread should join");
    }

    assert_eq!(peak.load(Ordering::SeqCst), 1);
}

#[test]
fn provider_runner_rejects_requests_after_budget_is_exhausted() {
    let mut limited = profile("runner");
    limited.daily_budget = Some(1);
    let runner = ProviderRunner::new(limited);

    runner
        .execute(context(), |_| Ok(ProviderRunSuccess::ok((), Some(200), 1)))
        .expect("first request should fit budget");

    let failure = runner
        .execute(context(), |_| Ok(ProviderRunSuccess::ok((), Some(200), 1)))
        .expect_err("second request should exceed budget");

    assert_eq!(failure.error.code, FailureCode::InternalError);
    assert_eq!(failure.audits.len(), 1);
    assert_eq!(failure.audits[0].result_status, "budget_exhausted");
}

fn update_peak(peak: &AtomicUsize, current: usize) {
    let mut observed = peak.load(Ordering::SeqCst);
    while current > observed {
        match peak.compare_exchange(observed, current, Ordering::SeqCst, Ordering::SeqCst) {
            Ok(_) => return,
            Err(next) => observed = next,
        }
    }
}
