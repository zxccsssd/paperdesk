use crate::event_bus::CoreEvent;
use crate::ContractError;

pub trait EventSink: Send + Sync {
    fn publish(&self, event: &CoreEvent) -> Result<(), ContractError>;

    fn publish_all(&self, events: &[CoreEvent]) -> Result<(), ContractError> {
        for event in events {
            self.publish(event)?;
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn publish(&self, _event: &CoreEvent) -> Result<(), ContractError> {
        Ok(())
    }
}
