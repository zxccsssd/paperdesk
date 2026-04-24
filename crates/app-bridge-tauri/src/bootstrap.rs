use crate::commands::{settings, tasks};
use crate::runtime::build_runtime;
use crate::state::BridgeState;
use std::path::PathBuf;
use tauri::{Builder, Manager, Runtime};

pub fn configure<R: Runtime>(builder: Builder<R>, workspace_root: PathBuf) -> Builder<R> {
    builder
        .setup(move |app| {
            let runtime = build_runtime(app.handle().clone(), workspace_root.clone())
                .map_err(to_boxed_setup_error)?;
            app.manage(BridgeState::new(runtime.facade()));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            settings::get_settings,
            settings::save_settings,
            settings::test_llm_provider,
            tasks::create_task,
            tasks::start_task,
            tasks::stop_task,
            tasks::retry_items,
            tasks::list_tasks,
            tasks::get_task_detail,
            tasks::get_task_items,
            tasks::get_task_provider_attempts,
            tasks::open_task_dir,
        ])
}

fn to_boxed_setup_error(error: paperdesk_core::ContractError) -> Box<dyn std::error::Error> {
    Box::new(error)
}
