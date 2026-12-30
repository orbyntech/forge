//! Jobs Forge starts on its own, in the name of a person.
//!
//! A job runs with somebody's rights. When Forge starts a stopped service
//! again, those are the rights of the person who deployed it last. The job
//! says that Forge started it, so the audit log does not read as if that
//! person had.

use serde_json::Value;

use crate::model::{Job, NewJob};

/// The payload field that marks such a job.
const AUTOMATIC: &str = "automatic";

impl NewJob {
    /// Marks the job as started by Forge, not by its principal.
    #[must_use]
    pub fn automatic(mut self) -> Self {
        if let Some(payload) = self.payload.as_object_mut() {
            payload.insert(AUTOMATIC.into(), Value::Bool(true));
        }

        self
    }
}

impl Job {
    /// Whether Forge started the job on its own ([`NewJob::automatic`]).
    #[must_use]
    pub fn is_automatic(&self) -> bool {
        self.payload.get(AUTOMATIC).and_then(Value::as_bool).unwrap_or(false)
    }
}
