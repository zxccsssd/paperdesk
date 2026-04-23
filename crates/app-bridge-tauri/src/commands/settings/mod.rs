use crate::error::BridgeResult;
use crate::state::BridgeState;
use paperdesk_core::{
    PaperdeskCore, SettingsPayload, SettingsResponse, TestLlmProviderPayload,
    TestLlmProviderResponse,
};
use tauri::State;

#[tauri::command]
pub fn get_settings(state: State<'_, BridgeState>) -> BridgeResult<SettingsResponse> {
    run_get_settings(state.facade())
}

#[tauri::command]
pub fn save_settings(
    state: State<'_, BridgeState>,
    payload: SettingsPayload,
) -> BridgeResult<SettingsResponse> {
    run_save_settings(state.facade(), payload)
}

#[tauri::command]
pub fn test_llm_provider(
    state: State<'_, BridgeState>,
    payload: TestLlmProviderPayload,
) -> BridgeResult<TestLlmProviderResponse> {
    run_test_llm_provider(state.facade(), payload)
}

pub fn run_get_settings(core: &impl PaperdeskCore) -> BridgeResult<SettingsResponse> {
    core.get_settings()
}

pub fn run_save_settings(
    core: &impl PaperdeskCore,
    payload: SettingsPayload,
) -> BridgeResult<SettingsResponse> {
    core.save_settings(payload)
}

pub fn run_test_llm_provider(
    core: &impl PaperdeskCore,
    payload: TestLlmProviderPayload,
) -> BridgeResult<TestLlmProviderResponse> {
    core.test_llm_provider(payload)
}
