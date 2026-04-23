use paperdesk_core::CoreFacade;

#[derive(Clone)]
pub struct BridgeState {
    facade: CoreFacade,
}

impl BridgeState {
    pub fn new(facade: CoreFacade) -> Self {
        Self { facade }
    }

    pub fn facade(&self) -> &CoreFacade {
        &self.facade
    }
}
