//! Windows: process actions through `processes_windows`.

use super::Signal;
use crate::telemetry::error::{TelemetryError, TelemetryResult};

pub(super) fn signal(pid: u32, started: u64, signal: Signal) -> TelemetryResult<bool> {
    match signal {
        Signal::Term => crate::telemetry::processes_windows::terminate(pid, started, false),
        Signal::Kill => crate::telemetry::processes_windows::terminate(pid, started, true),
        other => Err(TelemetryError::NoWindowsSignal { signal: other.as_str() }),
    }
}

pub(super) fn nice(_: u32, _: u64, _: i32) -> TelemetryResult<bool> {
    Err(TelemetryError::NiceOnWindows)
}

pub(super) fn priority_class(pid: u32, started: u64, class: super::PriorityClass) -> TelemetryResult<bool> {
    crate::telemetry::processes_windows::set_priority_class(pid, started, class)
}
