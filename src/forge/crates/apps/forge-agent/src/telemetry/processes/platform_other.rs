//! Other systems: process actions are refused.

use crate::error::AgentError;

const NO: &str = "process actions need a Linux or Windows node";

pub(super) fn signal(_: u32, _: u64, _: super::Signal) -> Result<bool, super::ActError> {
    Err(AgentError::unsupported(NO).into())
}

pub(super) fn nice(_: u32, _: u64, _: i32) -> Result<bool, super::ActError> {
    Err(AgentError::unsupported(NO).into())
}

pub(super) fn priority_class(_: u32, _: u64, _: super::PriorityClass) -> Result<bool, super::ActError> {
    Err(AgentError::unsupported(NO).into())
}
