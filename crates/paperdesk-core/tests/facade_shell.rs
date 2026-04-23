use paperdesk_core::{CoreFacade, FailureCode, FailureStage, PaperdeskCore};

#[test]
fn noop_facade_is_callable_and_returns_controlled_placeholder_errors() {
    let facade = CoreFacade::noop();

    let err = facade
        .list_tasks()
        .expect_err("M1 noop facade should stay unimplemented");
    assert_eq!(err.code, FailureCode::InternalError);
    assert_eq!(err.stage, FailureStage::Unknown);
    assert!(err.message.contains("M1 skeleton placeholder"));
}
