use super::AppRuntime;
use crate::{
    LlmProvider, LlmProviderConfig, ProviderDiagnosticsService, TestLlmProviderPayload,
    TestLlmProviderResponse,
};

#[derive(Clone)]
pub struct RuntimeProviderDiagnosticsService {
    runtime: AppRuntime,
}

impl RuntimeProviderDiagnosticsService {
    pub fn new(runtime: AppRuntime) -> Self {
        Self { runtime }
    }
}

impl ProviderDiagnosticsService for RuntimeProviderDiagnosticsService {
    fn test_llm_provider(
        &self,
        payload: TestLlmProviderPayload,
    ) -> Result<TestLlmProviderResponse, crate::ContractError> {
        let result = self
            .runtime
            .llm_provider()
            .health_check(LlmProviderConfig {
                base_url: payload.base_url,
                api_key: payload.api_key,
                model_name: payload.model_name,
                timeout_secs: payload.timeout_secs.max(1),
                enabled: true,
            })?;
        Ok(TestLlmProviderResponse { result })
    }
}
