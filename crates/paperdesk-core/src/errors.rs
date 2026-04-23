use crate::{FailureCode, FailureStage};
use serde::{Deserialize, Serialize};
use std::fmt::{Display, Formatter};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractError {
    pub code: FailureCode,
    pub stage: FailureStage,
    pub message: String,
}

impl ContractError {
    pub fn new(code: FailureCode, stage: FailureStage, message: impl Into<String>) -> Self {
        Self {
            code,
            stage,
            message: message.into(),
        }
    }
}

impl Display for ContractError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}::{:?}: {}", self.stage, self.code, self.message)
    }
}

impl std::error::Error for ContractError {}
