//! Agent updates: the bodies of updating agents, rolling them out in
//! batches and the automatic update window.

use forge_core::ServerId;
use serde::{Deserialize, Serialize};

/// Body of `POST /agents/rollouts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RolloutRequest {
    /// Nodes to update; empty: every outdated online Linux node.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub server_ids: Vec<ServerId>,
    /// Nodes per batch; the first batch is the canary.
    pub batch: usize,
}

/// Body of `PUT /agents/auto-update`: automatic agent updates and their
/// daily window (UTC).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AutoUpdateInput {
    pub enabled: bool,
    #[serde(default)]
    pub days: Vec<String>,
    #[serde(default = "default_start")]
    pub start: String,
    #[serde(default = "default_end")]
    pub end: String,
    #[serde(default = "default_batch")]
    pub batch: usize,
}

/// The window's default start, `HH:MM` UTC.
#[must_use]
pub fn default_start() -> String {
    "02:00".into()
}

/// The window's default end, `HH:MM` UTC.
#[must_use]
pub fn default_end() -> String {
    "05:00".into()
}

/// The default number of nodes per batch.
#[must_use]
pub const fn default_batch() -> usize {
    1
}

/// Body of `POST /agents/update`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateMany {
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub server_ids: Vec<ServerId>,
}

#[cfg(test)]
mod tests;
