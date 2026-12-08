//! Silences: the body of `POST /silences/{id}/extend`.

use forge_core::Timestamp;
use serde::{Deserialize, Serialize};

/// `POST /silences/{id}/extend`: the new end of a silence, as a time or as
/// a length added to the current end.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ExtendBody {
    /// The new end, in epoch milliseconds; later than the current end. Give
    /// this or `extend_secs`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<i64>"))]
    pub ends_at: Option<Timestamp>,
    /// Seconds to add to the current end. Give this or `ends_at`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extend_secs: Option<u64>,
}

#[cfg(test)]
mod tests;
