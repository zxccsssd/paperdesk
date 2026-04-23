use paperdesk_core::event_bus::{
    serialize_event, CoreEvent, EventBusConfig, InMemoryEventBus, TASK_LOG_APPENDED_EVENT_NAME,
    TASK_SUMMARY_UPDATED_EVENT_NAME,
};
use paperdesk_core::{LogLevel, TaskLogEntry, TaskSummarySnapshot, TaskSummaryUpdatedEvent};

#[test]
fn summary_events_are_throttled_and_latest_snapshot_is_flushed() {
    let mut bus = InMemoryEventBus::new(EventBusConfig {
        summary_throttle_ms: 500,
        log_batch_size: 2,
    });

    bus.emit_summary_updated(
        TaskSummaryUpdatedEvent {
            task_id: "task-1".to_string(),
            summary: TaskSummarySnapshot {
                total_items: 2,
                completed_items: 0,
                partial_success_items: 0,
                failed_items: 0,
                cancelled_items: 0,
                duplicate_items: 0,
            },
            occurred_at: "2026-04-22T00:00:00Z".to_string(),
        },
        0,
    );
    bus.emit_summary_updated(
        TaskSummaryUpdatedEvent {
            task_id: "task-1".to_string(),
            summary: TaskSummarySnapshot {
                total_items: 2,
                completed_items: 1,
                partial_success_items: 0,
                failed_items: 0,
                cancelled_items: 0,
                duplicate_items: 0,
            },
            occurred_at: "2026-04-22T00:00:01Z".to_string(),
        },
        100,
    );

    let events = bus.into_events();
    assert_eq!(events.len(), 2);
    assert!(matches!(events[0], CoreEvent::TaskSummaryUpdated(_)));
    assert!(matches!(events[1], CoreEvent::TaskSummaryUpdated(_)));
}

#[test]
fn log_entries_are_batched() {
    let mut bus = InMemoryEventBus::new(EventBusConfig {
        summary_throttle_ms: 500,
        log_batch_size: 2,
    });

    bus.append_log(
        "task-1",
        TaskLogEntry {
            level: LogLevel::Info,
            stage: "parse".to_string(),
            message: "first".to_string(),
            occurred_at: "2026-04-22T00:00:00Z".to_string(),
        },
    );
    bus.append_log(
        "task-1",
        TaskLogEntry {
            level: LogLevel::Info,
            stage: "parse".to_string(),
            message: "second".to_string(),
            occurred_at: "2026-04-22T00:00:01Z".to_string(),
        },
    );

    let events = bus.into_events();
    assert_eq!(events.len(), 1);
    let serialized = serialize_event(&events[0]).expect("event should serialize");
    assert_eq!(serialized.event_name, TASK_LOG_APPENDED_EVENT_NAME);
    assert!(serialized.payload_json.contains("first"));
    assert_ne!(serialized.event_name, TASK_SUMMARY_UPDATED_EVENT_NAME);
}
