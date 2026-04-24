use super::{
    RuntimeProviderDiagnosticsService, RuntimeSettingsApplicationService,
    RuntimeTaskApplicationService,
};
use crate::config::{fallback_backoff_policy, fallback_retry_policy};
use crate::storage::repository::{MigrationRepository, SettingsRepository, SqliteRepository};
use crate::task_engine::{ExecuteTaskRequest, TaskExecutionArtifacts, TaskExecutionReport};
use crate::{
    AppSettings, BackoffPolicy, ContractError, CoreFacade, LlmProvider, LlmProviderConfig,
    ProviderProfile, RetryPolicy,
};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use super::EventSink;

pub trait TaskExecutor: Send + Sync {
    fn execute_task(
        &self,
        settings: AppSettings,
        request: ExecuteTaskRequest,
    ) -> Result<(TaskExecutionReport, TaskExecutionArtifacts), ContractError>;
}

#[derive(Debug, Clone)]
pub struct RunningTaskHandle {
    stop_requested: Arc<AtomicBool>,
}

impl RunningTaskHandle {
    pub fn new() -> Self {
        Self {
            stop_requested: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn request_stop(&self) {
        self.stop_requested.store(true, Ordering::Relaxed);
    }

    pub fn is_stop_requested(&self) -> bool {
        self.stop_requested.load(Ordering::Relaxed)
    }

    pub fn signal(&self) -> Arc<AtomicBool> {
        self.stop_requested.clone()
    }
}

impl Default for RunningTaskHandle {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone)]
pub struct AppRuntime {
    workspace_root: PathBuf,
    repository: SqliteRepository,
    task_executor: Arc<dyn TaskExecutor>,
    llm_provider: Arc<dyn LlmProvider + Send + Sync>,
    event_sink: Arc<dyn EventSink>,
    running_tasks: Arc<Mutex<HashMap<String, RunningTaskHandle>>>,
}

impl AppRuntime {
    pub fn new(
        workspace_root: impl Into<PathBuf>,
        repository: SqliteRepository,
        task_executor: Arc<dyn TaskExecutor>,
        llm_provider: Arc<dyn LlmProvider + Send + Sync>,
        event_sink: Arc<dyn EventSink>,
    ) -> Result<Self, ContractError> {
        let workspace_root = workspace_root.into();
        repository.migrate_to_latest()?;
        let settings = match repository.load_settings()? {
            Some(settings) => {
                let settings = ensure_required_provider_profiles(&settings);
                repository.save_settings(&settings)?;
                settings
            }
            None => {
                let settings = default_app_settings(&workspace_root);
                repository.save_settings(&settings)?;
                settings
            }
        };
        initialize_workspace_dirs(&settings)?;

        Ok(Self {
            workspace_root,
            repository,
            task_executor,
            llm_provider,
            event_sink,
            running_tasks: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn facade(&self) -> CoreFacade {
        CoreFacade::new(
            Arc::new(RuntimeTaskApplicationService::new(self.clone())),
            Arc::new(RuntimeSettingsApplicationService::new(self.clone())),
            Arc::new(RuntimeProviderDiagnosticsService::new(self.clone())),
        )
    }

    pub fn workspace_root(&self) -> &Path {
        &self.workspace_root
    }

    pub fn repository(&self) -> &SqliteRepository {
        &self.repository
    }

    pub fn repository_clone(&self) -> SqliteRepository {
        self.repository.clone()
    }

    pub fn task_executor(&self) -> Arc<dyn TaskExecutor> {
        self.task_executor.clone()
    }

    pub fn llm_provider(&self) -> Arc<dyn LlmProvider + Send + Sync> {
        self.llm_provider.clone()
    }

    pub fn event_sink(&self) -> Arc<dyn EventSink> {
        self.event_sink.clone()
    }

    pub fn current_settings(&self) -> Result<AppSettings, ContractError> {
        Ok(self
            .repository
            .load_settings()?
            .map(|settings| ensure_required_provider_profiles(&settings))
            .unwrap_or_else(|| default_app_settings(&self.workspace_root)))
    }

    pub fn register_running_task(
        &self,
        task_id: impl Into<String>,
    ) -> Result<RunningTaskHandle, ContractError> {
        let task_id = task_id.into();
        let mut running_tasks = self.running_tasks.lock().map_err(|_| {
            crate::ContractError::new(
                crate::FailureCode::InternalError,
                crate::FailureStage::Unknown,
                "failed to acquire running task registry lock",
            )
        })?;

        if running_tasks.contains_key(&task_id) {
            return Err(crate::ContractError::new(
                crate::FailureCode::InternalError,
                crate::FailureStage::Unknown,
                format!("task `{task_id}` is already running"),
            ));
        }

        let handle = RunningTaskHandle::new();
        running_tasks.insert(task_id, handle.clone());
        Ok(handle)
    }

    pub fn running_task(&self, task_id: &str) -> Option<RunningTaskHandle> {
        self.running_tasks
            .lock()
            .ok()
            .and_then(|running_tasks| running_tasks.get(task_id).cloned())
    }

    pub fn clear_running_task(&self, task_id: &str) {
        if let Ok(mut running_tasks) = self.running_tasks.lock() {
            running_tasks.remove(task_id);
        }
    }
}

pub fn fixed_repository_db_path(workspace_root: &Path) -> PathBuf {
    workspace_root.join("data").join("paperdesk.sqlite3")
}

pub fn default_app_settings(workspace_root: &Path) -> AppSettings {
    AppSettings {
        workspace_root: workspace_root.to_string_lossy().into_owned(),
        tasks_root: workspace_root.join("tasks").to_string_lossy().into_owned(),
        db_path: fixed_repository_db_path(workspace_root)
            .to_string_lossy()
            .into_owned(),
        metadata_concurrency_default: 4,
        download_concurrency_default: 2,
        metadata_timeout_secs: 15,
        download_timeout_secs: 90,
        retry_limit_default: 2,
        provider_profiles: default_provider_profiles(),
        llm_provider_config: LlmProviderConfig {
            base_url: "http://127.0.0.1:1234/v1".to_string(),
            api_key: None,
            model_name: "local-model".to_string(),
            timeout_secs: 30,
            enabled: true,
        },
    }
}

pub fn default_provider_profiles() -> Vec<ProviderProfile> {
    vec![
        default_provider_profile(
            "crossref",
            "https://api.crossref.org",
            Some("researcher@example.com"),
        ),
        default_provider_profile(
            "unpaywall",
            "https://api.unpaywall.org",
            Some("researcher@example.com"),
        ),
        default_provider_profile("openalex", "https://api.openalex.org", None),
        default_provider_profile(
            "arxiv",
            "https://export.arxiv.org/api",
            Some("researcher@example.com"),
        ),
    ]
}

pub fn ensure_required_provider_profiles(settings: &AppSettings) -> AppSettings {
    let mut merged = settings.clone();

    for default_profile in default_provider_profiles() {
        let exists = merged.provider_profiles.iter().any(|profile| {
            profile
                .provider_name
                .trim()
                .eq_ignore_ascii_case(default_profile.provider_name.trim())
        });
        if !exists {
            merged.provider_profiles.push(default_profile);
        }
    }

    merged
}

fn default_provider_profile(
    provider_name: &str,
    base_url: &str,
    contact_email: Option<&str>,
) -> ProviderProfile {
    let provider_key = provider_name.trim().to_ascii_lowercase();
    let (max_concurrency, min_request_interval_ms) = match provider_key.as_str() {
        "arxiv" => (1, 3_000),
        _ => (2, 500),
    };

    ProviderProfile {
        provider_name: provider_name.to_string(),
        enabled: true,
        contact_email: contact_email.map(str::to_string),
        api_key: None,
        base_url: base_url.to_string(),
        max_concurrency,
        min_request_interval_ms,
        retry_policy: default_retry_policy(provider_name),
        backoff_policy: default_backoff_policy(),
        daily_budget: Some(5_000),
        user_agent_suffix: Some("paperdesk/0.1.0".to_string()),
    }
}

fn default_retry_policy(provider_name: &str) -> RetryPolicy {
    fallback_retry_policy(provider_name)
}

fn default_backoff_policy() -> BackoffPolicy {
    fallback_backoff_policy()
}

fn initialize_workspace_dirs(settings: &AppSettings) -> Result<(), ContractError> {
    fs::create_dir_all(Path::new(&settings.workspace_root)).map_err(init_io_error)?;
    fs::create_dir_all(Path::new(&settings.tasks_root)).map_err(init_io_error)?;
    if let Some(parent) = Path::new(&settings.db_path).parent() {
        fs::create_dir_all(parent).map_err(init_io_error)?;
    }
    Ok(())
}

fn init_io_error(error: std::io::Error) -> ContractError {
    ContractError::new(
        crate::FailureCode::MirrorWriteFailed,
        crate::FailureStage::StorageMirror,
        format!("workspace initialization failed: {error}"),
    )
}
