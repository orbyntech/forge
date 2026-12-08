//! Alerts: the alarm note bodies of `POST /alarms/{id}/acknowledge` and
//! `POST /alarms/{id}/notes`.

use serde::{Deserialize, Serialize};

/// A note for an alarm's timeline.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NoteInput {
    /// Free text, at most 2000 characters.
    #[serde(default)]
    pub note: String,
}

#[cfg(test)]
mod tests;
