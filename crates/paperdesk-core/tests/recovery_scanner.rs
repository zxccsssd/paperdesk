mod common;

use common::{sample_bundle, sample_item, temp_dir};
use paperdesk_core::recovery::RecoveryScanner;
use paperdesk_core::storage::repository::{
    MigrationRepository, SqliteRepository, TaskBundleRepository, MIRROR_STATE_PENDING_REPAIR,
};
use paperdesk_core::{FailureCode, FailureStage, ItemState, TaskStatus};
use std::fs;

#[test]
fn recovery_scanner_cleans_tmp_part_files_and_requeues_recoverable_work() {
    let workspace = temp_dir("recovery");
    let tasks_root = workspace.join("tasks");
    let db_path = workspace.join("paperdesk.db");
    let repository = SqliteRepository::new(&db_path);
    repository
        .migrate_to_latest()
        .expect("migrations should apply");

    let task_id = "task_recovery";
    let mut retry_item = sample_item(task_id, 2, ItemState::RetryScheduled);
    retry_item.failure_stage = Some(FailureStage::OaLookup);
    retry_item.failure_code = Some(FailureCode::OaNotFound);
    retry_item.failure_message = Some("no OA candidate returned".to_string());

    let items = vec![
        sample_item(task_id, 1, ItemState::CancelRequested),
        retry_item,
        sample_item(task_id, 3, ItemState::Completed),
    ];
    let mut bundle = sample_bundle(task_id, &tasks_root, items, TaskStatus::Running);
    bundle.mirror_state = MIRROR_STATE_PENDING_REPAIR.to_string();
    repository
        .save_task_bundle(&bundle)
        .expect("bundle should persist");

    let task_dir = tasks_root.join(task_id);
    fs::create_dir_all(task_dir.join("items").join("002")).expect("item dir should exist");
    fs::write(task_dir.join("task.json.tmp"), b"{}").expect("tmp task file should be created");
    fs::write(
        task_dir.join("items").join("002").join("paper.pdf.part"),
        b"%PDF-1.7 partial",
    )
    .expect("part file should be created");

    let outcome = RecoveryScanner::new(repository.clone())
        .recover_task(task_id, &tasks_root, "2026-04-22T01:00:00Z")
        .expect("recovery should succeed");

    assert_eq!(outcome.bundle.task.status, TaskStatus::Queued);
    assert!(outcome.cleaned_paths.iter().any(|path| {
        path.file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.ends_with(".tmp") || name.ends_with(".part"))
            .unwrap_or(false)
    }));

    let loaded = repository
        .load_task_bundle(task_id)
        .expect("bundle load should succeed")
        .expect("task should exist");
    assert_eq!(loaded.task.status, TaskStatus::Queued);
    assert_eq!(loaded.items[0].state, ItemState::Cancelled);
    assert_eq!(loaded.items[1].state, ItemState::RetryScheduled);
    assert_eq!(loaded.items[2].state, ItemState::DownloadingPdf);
    assert!(task_dir.join("task.json").exists());
    assert!(task_dir.join("summary.json").exists());
    assert!(task_dir.join("events.log").exists());
    assert!(task_dir.join("failures.csv").exists());
}
