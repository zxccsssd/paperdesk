#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

fn main() {
    let workspace_root = std::env::var("PAPERDESK_WORKSPACE_ROOT")
        .map(PathBuf::from)
        .or_else(|_| std::env::current_dir())
        .unwrap_or_else(|_| PathBuf::from("."));

    app_bridge_tauri::bootstrap::configure(tauri::Builder::default(), workspace_root)
        .run(tauri::generate_context!())
        .expect("failed to run paperdesk desktop app");
}
