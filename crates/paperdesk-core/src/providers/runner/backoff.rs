use crate::BackoffPolicy;

pub fn compute_backoff_delay_ms(policy: &BackoffPolicy, attempt_no: u8, request_key: &str) -> u64 {
    let exponent = u32::from(attempt_no.saturating_sub(1)).min(10);
    let nominal = policy
        .base_delay_ms
        .saturating_mul(1_u64 << exponent)
        .min(policy.max_delay_ms.max(policy.base_delay_ms));
    let lower_bound = nominal / 2;
    let span = nominal.saturating_sub(lower_bound).max(1);
    let jitter = deterministic_jitter(request_key, attempt_no) % span;
    lower_bound.saturating_add(jitter)
}

fn deterministic_jitter(request_key: &str, attempt_no: u8) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in request_key.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash ^= u64::from(attempt_no);
    hash = hash.wrapping_mul(0x100000001b3);
    hash
}
