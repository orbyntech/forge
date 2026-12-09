//! Other systems: process actions are refused.

use crate::telemetry::error::{TelemetryError, TelemetryResult};

pub(super) fn signal(_: u32, _: u64, _: super::Signal) -> TelemetryResult<bool> {
    Err(TelemetryError::NoProcessActions)
}

pub(super) fn nice(_: u32, _: u64, _: i32) -> TelemetryResult<bool> {
    Err(TelemetryError::NoProcessActions)
}

pub(super) fn priority_class(_: u32, _: u64, _: super::PriorityClass) -> TelemetryResult<bool> {
    Err(TelemetryError::NoProcessActions)
}
