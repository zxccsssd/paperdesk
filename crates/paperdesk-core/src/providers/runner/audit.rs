use super::ProviderRunContext;
use crate::{current_epoch_ms, FailureCode, ProviderAttemptAudit};

pub fn build_attempt_audit(
    context: &ProviderRunContext,
    attempt_no: u8,
    http_status: Option<u16>,
    result_status: &str,
    error_code: Option<FailureCode>,
    latency_ms: u64,
    budget_cost: u32,
    started_at: String,
    finished_at: String,
) -> ProviderAttemptAudit {
    let monotonic_part = current_epoch_ms();
    ProviderAttemptAudit {
        attempt_id: format!(
            "{}:{}:{}:{}:{}",
            context.provider_name, context.stage, context.request_key, attempt_no, monotonic_part
        ),
        task_id: "unknown-task".to_string(),
        item_id: "unknown-item".to_string(),
        provider_name: context.provider_name.clone(),
        provider_kind: context.provider_kind,
        stage: context.stage.clone(),
        request_key: context.request_key.clone(),
        http_status,
        result_status: result_status.to_string(),
        error_code,
        latency_ms,
        attempt_no,
        budget_cost,
        started_at,
        finished_at,
    }
}
