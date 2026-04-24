use paperdesk_core::{
    CreateTaskPayload, SettingsPayload, TaskDetailResponse, TaskItemStateChangedEvent,
    TaskSummaryUpdatedEvent,
};

#[test]
fn create_task_payload_sample_matches_dto() {
    let raw = include_str!("../../../samples/create_task.payload.json");
    let parsed: CreateTaskPayload = serde_json::from_str(raw).expect("valid create_task payload");
    assert_eq!(parsed.display_name, "demo-doi-batch");
}

#[test]
fn task_item_state_changed_event_sample_matches_dto() {
    let raw = include_str!("../../../samples/task_item_state_changed.event.json");
    let parsed: TaskItemStateChangedEvent =
        serde_json::from_str(raw).expect("valid task item event");
    assert_eq!(parsed.seq_no, 1);
}

#[test]
fn task_summary_updated_event_sample_matches_dto() {
    let raw = include_str!("../../../samples/task_summary_updated.event.json");
    let parsed: TaskSummaryUpdatedEvent = serde_json::from_str(raw).expect("valid summary event");
    assert_eq!(parsed.summary.total_items, 3);
}

#[test]
fn task_detail_response_sample_matches_dto() {
    let raw = include_str!("../../../samples/task_detail.response.json");
    let parsed: TaskDetailResponse = serde_json::from_str(raw).expect("valid task detail");
    assert_eq!(parsed.items.len(), 2);
}

#[test]
fn settings_payload_sample_matches_dto() {
    let raw = include_str!("../../../samples/settings.payload.json");
    let parsed: SettingsPayload = serde_json::from_str(raw).expect("valid settings payload");
    assert_eq!(parsed.provider_profiles.len(), 4);
}
