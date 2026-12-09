//! System updates: the body of `POST /system/update/apply`.

use serde::{Deserialize, Serialize};

/// `POST /system/update/apply`: the server version to install and how the
/// agents follow.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ApplyRequest {
    /// The version to install: any listed release strictly newer than this one.
    pub version: String,
    /// `rollout` (default): after the new server serves, update outdated
    /// Linux agents to it in canary batches; `none`: leave the agents.
    #[serde(default)]
    pub agents: Option<String>,
    /// Nodes per batch for the agent rollout (1-100, default 1).
    #[serde(default)]
    pub batch: Option<usize>,
}

#[cfg(test)]
mod tests;
