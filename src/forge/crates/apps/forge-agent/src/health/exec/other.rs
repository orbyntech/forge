//! Command checks where the system offers no confinement: all refused.

use std::path::PathBuf;

use super::{CheckRef, ExecResult, Refusal};

/// Runs command checks; on this system it refuses them all.
#[derive(Debug)]
pub struct Runner;

impl Runner {
    #[must_use]
    pub fn new(_dir: PathBuf) -> Self {
        Self
    }

    #[allow(clippy::unused_async, reason = "the Linux form awaits; one signature for both")]
    pub async fn run(&self, _r: &CheckRef) -> ExecResult {
        ExecResult::Refused { why: Refusal::Unsupported }
    }
}
