//! Windows: process actions through `processes_windows`.

use super::Signal;
use crate::error::AgentError;

pub(super) fn signal(pid: u32, started: u64, signal: Signal) -> Result<bool, super::ActError> {
    match signal {
        Signal::Term => crate::telemetry::processes_windows::terminate(pid, started, false),
        Signal::Kill => crate::telemetry::processes_windows::terminate(pid, started, true),
        other => Err(AgentError::unsupported(format!(
            "Windows has no `{}` signal; use End task or End process",
            other.as_str()
        ))
        .into()),
    }
}

pub(super) fn nice(_: u32, _: u64, _: i32) -> Result<bool, super::ActError> {
    Err(AgentError::unsupported("Windows uses priority classes, not nice values").into())
}

pub(super) fn priority_class(pid: u32, started: u64, class: super::PriorityClass) -> Result<bool, super::ActError> {
    crate::telemetry::processes_windows::set_priority_class(pid, started, class)
}
