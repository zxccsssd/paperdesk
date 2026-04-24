use crate::{
    ContractError, CreateTaskPayload, CreateTaskResponse, FailureCode, FailureStage,
    GetTaskItemsResponse, GetTaskProviderAttemptsResponse, SettingsPayload, SettingsResponse,
    TaskDetailResponse, TaskFilter, TaskListItem, TestLlmProviderPayload, TestLlmProviderResponse,
};
use std::sync::Arc;

pub trait PaperdeskCore {
    fn create_task(&self, payload: CreateTaskPayload) -> Result<CreateTaskResponse, ContractError>;
    fn start_task(&self, task_id: &str) -> Result<(), ContractError>;
    fn stop_task(&self, task_id: &str) -> Result<(), ContractError>;
    fn retry_items(&self, task_id: &str, item_ids: Vec<String>) -> Result<(), ContractError>;
    fn list_tasks(&self) -> Result<Vec<TaskListItem>, ContractError>;
    fn get_task_detail(&self, task_id: &str) -> Result<TaskDetailResponse, ContractError>;
    fn get_task_items(
        &self,
        task_id: &str,
        filter: TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError>;
    fn get_task_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError>;
    fn get_settings(&self) -> Result<SettingsResponse, ContractError>;
    fn save_settings(&self, payload: SettingsPayload) -> Result<SettingsResponse, ContractError>;
    fn test_llm_provider(
        &self,
        payload: TestLlmProviderPayload,
    ) -> Result<TestLlmProviderResponse, ContractError>;
}

pub trait TaskApplicationService: Send + Sync {
    fn create_task(&self, payload: CreateTaskPayload) -> Result<CreateTaskResponse, ContractError>;
    fn start_task(&self, task_id: &str) -> Result<(), ContractError>;
    fn stop_task(&self, task_id: &str) -> Result<(), ContractError>;
    fn retry_items(&self, task_id: &str, item_ids: Vec<String>) -> Result<(), ContractError>;
    fn list_tasks(&self) -> Result<Vec<TaskListItem>, ContractError>;
    fn get_task_detail(&self, task_id: &str) -> Result<TaskDetailResponse, ContractError>;
    fn get_task_items(
        &self,
        task_id: &str,
        filter: TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError>;
    fn get_task_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError>;
}

pub trait SettingsApplicationService: Send + Sync {
    fn get_settings(&self) -> Result<SettingsResponse, ContractError>;
    fn save_settings(&self, payload: SettingsPayload) -> Result<SettingsResponse, ContractError>;
}

pub trait ProviderDiagnosticsService: Send + Sync {
    fn test_llm_provider(
        &self,
        payload: TestLlmProviderPayload,
    ) -> Result<TestLlmProviderResponse, ContractError>;
}

#[derive(Clone)]
pub struct CoreFacade {
    task_service: Arc<dyn TaskApplicationService>,
    settings_service: Arc<dyn SettingsApplicationService>,
    diagnostics_service: Arc<dyn ProviderDiagnosticsService>,
}

impl CoreFacade {
    pub fn new(
        task_service: Arc<dyn TaskApplicationService>,
        settings_service: Arc<dyn SettingsApplicationService>,
        diagnostics_service: Arc<dyn ProviderDiagnosticsService>,
    ) -> Self {
        Self {
            task_service,
            settings_service,
            diagnostics_service,
        }
    }

    pub fn noop() -> Self {
        Self::new(
            Arc::new(NoopTaskApplicationService),
            Arc::new(NoopSettingsApplicationService),
            Arc::new(NoopProviderDiagnosticsService),
        )
    }
}

impl Default for CoreFacade {
    fn default() -> Self {
        Self::noop()
    }
}

impl PaperdeskCore for CoreFacade {
    fn create_task(&self, payload: CreateTaskPayload) -> Result<CreateTaskResponse, ContractError> {
        self.task_service.create_task(payload)
    }

    fn start_task(&self, task_id: &str) -> Result<(), ContractError> {
        self.task_service.start_task(task_id)
    }

    fn stop_task(&self, task_id: &str) -> Result<(), ContractError> {
        self.task_service.stop_task(task_id)
    }

    fn retry_items(&self, task_id: &str, item_ids: Vec<String>) -> Result<(), ContractError> {
        self.task_service.retry_items(task_id, item_ids)
    }

    fn list_tasks(&self) -> Result<Vec<TaskListItem>, ContractError> {
        self.task_service.list_tasks()
    }

    fn get_task_detail(&self, task_id: &str) -> Result<TaskDetailResponse, ContractError> {
        self.task_service.get_task_detail(task_id)
    }

    fn get_task_items(
        &self,
        task_id: &str,
        filter: TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError> {
        self.task_service.get_task_items(task_id, filter)
    }

    fn get_task_provider_attempts(
        &self,
        task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError> {
        self.task_service.get_task_provider_attempts(task_id)
    }

    fn get_settings(&self) -> Result<SettingsResponse, ContractError> {
        self.settings_service.get_settings()
    }

    fn save_settings(&self, payload: SettingsPayload) -> Result<SettingsResponse, ContractError> {
        self.settings_service.save_settings(payload)
    }

    fn test_llm_provider(
        &self,
        payload: TestLlmProviderPayload,
    ) -> Result<TestLlmProviderResponse, ContractError> {
        self.diagnostics_service.test_llm_provider(payload)
    }
}

#[derive(Debug, Default)]
pub struct NoopTaskApplicationService;

impl TaskApplicationService for NoopTaskApplicationService {
    fn create_task(
        &self,
        _payload: CreateTaskPayload,
    ) -> Result<CreateTaskResponse, ContractError> {
        Err(m1_placeholder_error("create_task"))
    }

    fn start_task(&self, _task_id: &str) -> Result<(), ContractError> {
        Err(m1_placeholder_error("start_task"))
    }

    fn stop_task(&self, _task_id: &str) -> Result<(), ContractError> {
        Err(m1_placeholder_error("stop_task"))
    }

    fn retry_items(&self, _task_id: &str, _item_ids: Vec<String>) -> Result<(), ContractError> {
        Err(m1_placeholder_error("retry_items"))
    }

    fn list_tasks(&self) -> Result<Vec<TaskListItem>, ContractError> {
        Err(m1_placeholder_error("list_tasks"))
    }

    fn get_task_detail(&self, _task_id: &str) -> Result<TaskDetailResponse, ContractError> {
        Err(m1_placeholder_error("get_task_detail"))
    }

    fn get_task_items(
        &self,
        _task_id: &str,
        _filter: TaskFilter,
    ) -> Result<GetTaskItemsResponse, ContractError> {
        Err(m1_placeholder_error("get_task_items"))
    }

    fn get_task_provider_attempts(
        &self,
        _task_id: &str,
    ) -> Result<GetTaskProviderAttemptsResponse, ContractError> {
        Err(m1_placeholder_error("get_task_provider_attempts"))
    }
}

#[derive(Debug, Default)]
pub struct NoopSettingsApplicationService;

impl SettingsApplicationService for NoopSettingsApplicationService {
    fn get_settings(&self) -> Result<SettingsResponse, ContractError> {
        Err(m1_placeholder_error("get_settings"))
    }

    fn save_settings(&self, _payload: SettingsPayload) -> Result<SettingsResponse, ContractError> {
        Err(m1_placeholder_error("save_settings"))
    }
}

#[derive(Debug, Default)]
pub struct NoopProviderDiagnosticsService;

impl ProviderDiagnosticsService for NoopProviderDiagnosticsService {
    fn test_llm_provider(
        &self,
        _payload: TestLlmProviderPayload,
    ) -> Result<TestLlmProviderResponse, ContractError> {
        Err(m1_placeholder_error("test_llm_provider"))
    }
}

fn m1_placeholder_error(method: &str) -> ContractError {
    ContractError::new(
        FailureCode::InternalError,
        FailureStage::Unknown,
        format!(
            "M1 skeleton placeholder: `{method}` is routed through the facade but not wired to a concrete service yet"
        ),
    )
}
