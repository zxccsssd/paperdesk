mod audit;
mod backoff;
mod policy;

pub use audit::build_attempt_audit;
pub use backoff::compute_backoff_delay_ms;
pub use policy::{failure_code_name, is_retryable, normalize_profile};

use crate::config::normalize_provider_profile;
use crate::{
    current_epoch_ms, iso8601_utc_from_epoch_ms, sleep_millis, BackoffPolicy, ContractError,
    DownloadFailureDiagnostic, FailureCode, FailureStage, ProviderAttemptAudit, ProviderFailure,
    ProviderKind, ProviderProfile, RetryPolicy,
};
use std::sync::{Arc, Condvar, Mutex};

#[derive(Debug, Clone)]
pub struct ProviderRunContext {
    pub provider_name: String,
    pub provider_kind: ProviderKind,
    pub stage: String,
    pub failure_stage: FailureStage,
    pub request_key: String,
    pub budget_cost: u32,
}

#[derive(Debug, Clone)]
pub struct ProviderRunSuccess<T> {
    pub value: T,
    pub http_status: Option<u16>,
    pub result_status: String,
    pub budget_cost: u32,
}

impl<T> ProviderRunSuccess<T> {
    pub fn ok(value: T, http_status: Option<u16>, budget_cost: u32) -> Self {
        Self {
            value,
            http_status,
            result_status: "ok".to_string(),
            budget_cost,
        }
    }
}

#[derive(Debug, Clone)]
pub struct ProviderRunError {
    pub error: ContractError,
    pub http_status: Option<u16>,
    pub result_status: String,
    pub budget_cost: u32,
    pub download_diagnostic: Option<DownloadFailureDiagnostic>,
}

impl ProviderRunError {
    pub fn new(
        error: ContractError,
        http_status: Option<u16>,
        result_status: impl Into<String>,
        budget_cost: u32,
    ) -> Self {
        Self {
            error,
            http_status,
            result_status: result_status.into(),
            budget_cost,
            download_diagnostic: None,
        }
    }

    pub fn with_download_diagnostic(mut self, diagnostic: DownloadFailureDiagnostic) -> Self {
        self.download_diagnostic = Some(diagnostic);
        self
    }
}

#[derive(Debug, Default)]
struct ProviderRunnerState {
    in_flight: u16,
    day_bucket: u64,
    spent_budget: u32,
    next_ready_epoch_ms: u64,
}

#[derive(Debug, Default)]
struct ProviderRunnerInner {
    state: Mutex<ProviderRunnerState>,
    condvar: Condvar,
}

#[derive(Debug, Clone)]
pub struct ProviderRunner {
    profile: ProviderProfile,
    retry_policy: RetryPolicy,
    backoff_policy: BackoffPolicy,
    inner: Arc<ProviderRunnerInner>,
}

impl ProviderRunner {
    pub fn new(profile: ProviderProfile) -> Self {
        let profile = normalize_provider_profile(&profile);
        let retry_policy = profile.retry_policy.clone();
        let backoff_policy = profile.backoff_policy.clone();

        Self {
            profile,
            retry_policy,
            backoff_policy,
            inner: Arc::new(ProviderRunnerInner::default()),
        }
    }

    pub fn profile(&self) -> &ProviderProfile {
        &self.profile
    }

    pub fn execute<T, F>(
        &self,
        context: ProviderRunContext,
        mut operation: F,
    ) -> Result<(T, Vec<ProviderAttemptAudit>), ProviderFailure>
    where
        F: FnMut(u8) -> Result<ProviderRunSuccess<T>, ProviderRunError>,
    {
        if !self.profile.enabled {
            let error = ContractError::new(
                FailureCode::InternalError,
                context.failure_stage,
                format!("provider `{}` is disabled", self.profile.provider_name),
            );
            let audit = self.preflight_audit(&context, 1, None, "disabled", Some(error.code), 0, 0);
            return Err(ProviderFailure {
                error,
                audits: vec![audit],
                download_diagnostic: None,
            });
        }

        self.acquire_slot();

        let result = self.execute_inner(context, &mut operation);
        self.release_slot();
        result
    }

    fn execute_inner<T, F>(
        &self,
        context: ProviderRunContext,
        operation: &mut F,
    ) -> Result<(T, Vec<ProviderAttemptAudit>), ProviderFailure>
    where
        F: FnMut(u8) -> Result<ProviderRunSuccess<T>, ProviderRunError>,
    {
        let mut audits = Vec::new();
        let max_attempts = self.retry_policy.max_attempts.max(1);

        for attempt_no in 1..=max_attempts {
            if let Err(error) = self.wait_for_interval_and_budget(&context, attempt_no) {
                audits.extend(error.audits);
                return Err(ProviderFailure {
                    error: error.error,
                    audits,
                    download_diagnostic: error.download_diagnostic,
                });
            }

            let started_at_ms = current_epoch_ms();
            let started_at = iso8601_utc_from_epoch_ms(started_at_ms);
            let response = operation(attempt_no);
            let finished_at_ms = current_epoch_ms();
            let finished_at = iso8601_utc_from_epoch_ms(finished_at_ms);
            let latency_ms = finished_at_ms.saturating_sub(started_at_ms);

            match response {
                Ok(success) => {
                    self.record_budget_and_interval(
                        success.budget_cost.max(context.budget_cost.max(1)),
                    );
                    audits.push(build_attempt_audit(
                        &context,
                        attempt_no,
                        success.http_status,
                        &success.result_status,
                        None,
                        latency_ms,
                        success.budget_cost.max(context.budget_cost.max(1)),
                        started_at,
                        finished_at,
                    ));
                    return Ok((success.value, audits));
                }
                Err(error) => {
                    self.record_budget_and_interval(
                        error.budget_cost.max(context.budget_cost.max(1)),
                    );
                    audits.push(build_attempt_audit(
                        &context,
                        attempt_no,
                        error.http_status,
                        &error.result_status,
                        Some(error.error.code),
                        latency_ms,
                        error.budget_cost.max(context.budget_cost.max(1)),
                        started_at,
                        finished_at,
                    ));

                    if attempt_no < max_attempts
                        && is_retryable(&self.retry_policy, error.http_status, error.error.code)
                    {
                        let delay_ms = compute_backoff_delay_ms(
                            &self.backoff_policy,
                            attempt_no,
                            &context.request_key,
                        );
                        if delay_ms > 0 {
                            sleep_millis(delay_ms);
                        }
                        continue;
                    }

                    return Err(ProviderFailure {
                        error: error.error,
                        audits,
                        download_diagnostic: error.download_diagnostic,
                    });
                }
            }
        }

        Err(ProviderFailure {
            error: ContractError::new(
                FailureCode::InternalError,
                context.failure_stage,
                format!(
                    "provider `{}` exhausted attempts without a terminal result",
                    self.profile.provider_name
                ),
            ),
            audits,
            download_diagnostic: None,
        })
    }

    fn acquire_slot(&self) {
        let max_concurrency = self.profile.max_concurrency.max(1);
        let mut guard = self
            .inner
            .state
            .lock()
            .expect("provider runner lock poisoned");
        while guard.in_flight >= max_concurrency {
            guard = self
                .inner
                .condvar
                .wait(guard)
                .expect("provider runner condvar poisoned");
        }
        guard.in_flight += 1;
    }

    fn release_slot(&self) {
        let mut guard = self
            .inner
            .state
            .lock()
            .expect("provider runner lock poisoned");
        guard.in_flight = guard.in_flight.saturating_sub(1);
        self.inner.condvar.notify_one();
    }

    fn wait_for_interval_and_budget(
        &self,
        context: &ProviderRunContext,
        attempt_no: u8,
    ) -> Result<(), ProviderFailure> {
        loop {
            let now_ms = current_epoch_ms();
            let wait_ms = {
                let mut guard = self
                    .inner
                    .state
                    .lock()
                    .expect("provider runner lock poisoned");
                refresh_budget_window(&mut guard, now_ms);

                let projected_cost = context.budget_cost.max(1);
                if let Some(daily_budget) = self.profile.daily_budget {
                    if guard.spent_budget.saturating_add(projected_cost) > daily_budget {
                        let error = ContractError::new(
                            FailureCode::InternalError,
                            context.failure_stage,
                            format!(
                                "provider `{}` exceeded configured daily budget",
                                self.profile.provider_name
                            ),
                        );
                        let audit = self.preflight_audit(
                            context,
                            attempt_no,
                            None,
                            "budget_exhausted",
                            Some(error.code),
                            projected_cost,
                            0,
                        );
                        return Err(ProviderFailure {
                            error,
                            audits: vec![audit],
                            download_diagnostic: None,
                        });
                    }
                }

                guard.next_ready_epoch_ms.saturating_sub(now_ms)
            };

            if wait_ms == 0 {
                return Ok(());
            }
            sleep_millis(wait_ms);
        }
    }

    fn record_budget_and_interval(&self, budget_cost: u32) {
        let mut guard = self
            .inner
            .state
            .lock()
            .expect("provider runner lock poisoned");
        let now_ms = current_epoch_ms();
        refresh_budget_window(&mut guard, now_ms);
        guard.spent_budget = guard.spent_budget.saturating_add(budget_cost);
        guard.next_ready_epoch_ms = now_ms.saturating_add(self.profile.min_request_interval_ms);
    }

    fn preflight_audit(
        &self,
        context: &ProviderRunContext,
        attempt_no: u8,
        http_status: Option<u16>,
        result_status: &str,
        error_code: Option<FailureCode>,
        budget_cost: u32,
        latency_ms: u64,
    ) -> ProviderAttemptAudit {
        let now_ms = current_epoch_ms();
        let now = iso8601_utc_from_epoch_ms(now_ms);
        build_attempt_audit(
            context,
            attempt_no,
            http_status,
            result_status,
            error_code,
            latency_ms,
            budget_cost,
            now.clone(),
            now,
        )
    }
}

fn refresh_budget_window(state: &mut ProviderRunnerState, now_ms: u64) {
    let day_bucket = now_ms / 86_400_000;
    if state.day_bucket != day_bucket {
        state.day_bucket = day_bucket;
        state.spent_budget = 0;
    }
}
