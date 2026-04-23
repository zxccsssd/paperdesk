use paperdesk_core::storage::paths::{format_item_id, format_item_seq, TaskPaths};
use std::path::PathBuf;

#[test]
fn task_paths_follow_the_frozen_m1_layout_rules() {
    let tasks_root = PathBuf::from(r"D:\paperdesk-data\tasks");
    let paths = TaskPaths::new(tasks_root.clone(), "task-001");

    assert_eq!(paths.task_dir(), tasks_root.join("task-001"));
    assert_eq!(
        paths.task_json(),
        tasks_root.join("task-001").join("task.json")
    );
    assert_eq!(
        paths.task_json_tmp(),
        tasks_root.join("task-001").join("task.json.tmp")
    );
    assert_eq!(
        paths.summary_json_tmp(),
        tasks_root.join("task-001").join("summary.json.tmp")
    );

    let item = paths.item(7);
    assert_eq!(format_item_seq(7), "007");
    assert_eq!(format_item_id("task-001", 7), "task-001_item_007");
    assert_eq!(
        item.dir(),
        tasks_root.join("task-001").join("items").join("007")
    );
    assert_eq!(
        item.pdf_part(),
        tasks_root
            .join("task-001")
            .join("items")
            .join("007")
            .join("paper.pdf.part")
    );
    assert_eq!(
        item.metadata_json_tmp(),
        tasks_root
            .join("task-001")
            .join("items")
            .join("007")
            .join("metadata.json.tmp")
    );
    assert_eq!(
        item.source_json_tmp(),
        tasks_root
            .join("task-001")
            .join("items")
            .join("007")
            .join("source.json.tmp")
    );
}
