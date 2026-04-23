mod common;

use common::{sample_bundle, sample_item, temp_dir};
use paperdesk_core::storage::repository::{
    MigrationRepository, SqliteRepository, TaskBundleRepository, MIRROR_STATE_PENDING_REPAIR,
    MIRROR_STATE_READY,
};
use paperdesk_core::storage::writer::{FixedDualWriteCoordinator, TaskWriteBundle};
use paperdesk_core::{ItemState, TaskStatus};

#[test]
fn dual_write_success_persists_sqlite_and_file_mirrors() {
    let workspace = temp_dir("writer_success");
    let tasks_root = workspace.join("tasks");
    let db_path = workspace.join("paperdesk.db");
    let repository = SqliteRepository::new(&db_path);
    repository
        .migrate_to_latest()
        .expect("migrations should apply");

    let task_id = "task_writer_success";
    let bundle = sample_bundle(
        task_id,
        &tasks_root,
        vec![sample_item(task_id, 1, ItemState::Completed)],
        TaskStatus::Completed,
    );
    let write_bundle = TaskWriteBundle::from_snapshot(bundle)
        .with_item_pdf_bytes(1, b"%PDF-1.7 test pdf".to_vec());

    FixedDualWriteCoordinator::new(repository.clone())
        .persist(&tasks_root, &write_bundle)
        .expect("dual write should succeed");

    let loaded = repository
        .load_task_bundle(task_id)
        .expect("bundle load should succeed")
        .expect("task should exist");
    assert_eq!(loaded.mirror_state, MIRROR_STATE_READY);

    let task_dir = tasks_root.join(task_id);
    assert!(task_dir.join("task.json").exists());
    assert!(task_dir.join("summary.json").exists());
    assert!(task_dir
        .join("items")
        .join("001")
        .join("metadata.json")
        .exists());
    assert!(task_dir
        .join("items")
        .join("001")
        .join("source.json")
        .exists());
    assert!(task_dir
        .join("items")
        .join("001")
        .join("paper.pdf")
        .exists());
    assert!(task_dir.join("events.log").exists());
    assert!(task_dir.join("failures.csv").exists());
}

#[test]
fn dual_write_failure_downgrades_terminal_items_and_marks_pending_repair() {
    let workspace = temp_dir("writer_failure");
    let tasks_root = workspace.join("tasks");
    let db_path = workspace.join("paperdesk.db");
    let repository = SqliteRepository::new(&db_path);
    repository
        .migrate_to_latest()
        .expect("migrations should apply");

    let task_id = "task_writer_failure";
    let bundle = sample_bundle(
        task_id,
        &tasks_root,
        vec![sample_item(task_id, 1, ItemState::Completed)],
        TaskStatus::Completed,
    );
    let write_bundle =
        TaskWriteBundle::from_snapshot(bundle).with_item_pdf_bytes(1, b"<html>403</html>".to_vec());

    let error = FixedDualWriteCoordinator::new(repository.clone())
        .persist(&tasks_root, &write_bundle)
        .expect_err("invalid pdf bytes should fail the mirror step");
    assert!(!error.message.is_empty());

    let loaded = repository
        .load_task_bundle(task_id)
        .expect("bundle load should succeed")
        .expect("task should exist");
    assert_eq!(loaded.mirror_state, MIRROR_STATE_PENDING_REPAIR);
    assert_eq!(loaded.task.status, TaskStatus::Queued);
    assert_eq!(loaded.items[0].state, ItemState::DownloadingPdf);
    assert!(!tasks_root
        .join(task_id)
        .join("items")
        .join("001")
        .join("paper.pdf")
        .exists());
}
