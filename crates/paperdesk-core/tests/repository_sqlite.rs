mod common;

use common::{sample_bundle, sample_item, sample_task, temp_dir};
use paperdesk_core::storage::repository::{
    MigrationRepository, SqliteRepository, TaskBundleRepository, TaskRepository,
};
use paperdesk_core::{ItemState, TaskStatus};

#[test]
fn sqlite_repository_supports_crud_and_rolls_back_failed_snapshot_transactions() {
    let workspace = temp_dir("sqlite_repo");
    let tasks_root = workspace.join("tasks");
    let db_path = workspace.join("paperdesk.db");
    let repository = SqliteRepository::new(&db_path);
    repository
        .migrate_to_latest()
        .expect("migrations should apply");

    let task_id = "task_repo_ok";
    let items = vec![sample_item(task_id, 1, ItemState::Completed)];
    let bundle = sample_bundle(task_id, &tasks_root, items.clone(), TaskStatus::Completed);
    repository
        .save_task_bundle(&bundle)
        .expect("bundle should persist");

    let listed = repository.list_tasks().expect("tasks should list");
    assert_eq!(listed.len(), 1);

    let loaded = repository
        .load_task_bundle(task_id)
        .expect("bundle load should succeed")
        .expect("task should exist");
    assert_eq!(loaded.items.len(), 1);
    assert_eq!(loaded.events.len(), 1);
    assert_eq!(loaded.audits.len(), 1);

    let detail = repository
        .get_task_detail(task_id)
        .expect("detail lookup should succeed")
        .expect("detail should exist");
    assert_eq!(detail.items[0].state, ItemState::Completed);

    let rollback_task_id = "task_repo_rollback";
    let rollback_task = sample_task(rollback_task_id, &tasks_root, &items, TaskStatus::Completed);
    let duplicate_items = vec![
        sample_item(rollback_task_id, 1, ItemState::Completed),
        sample_item(rollback_task_id, 1, ItemState::Completed),
    ];
    let error = repository
        .create_task_snapshot(&rollback_task, &duplicate_items)
        .expect_err("duplicate rows should fail the transaction");
    assert!(error.message.contains("sqlite"));
    assert!(repository
        .get_task(rollback_task_id)
        .expect("task lookup should succeed")
        .is_none());
}
