//! Services: the bodies of watching an image tag, converting a service to
//! a stack and scaling it.

use forge_core::ServerId;
use serde::{Deserialize, Serialize};

/// Body of `PUT /services/{id}/watch` (and `PUT /stacks/{id}/watch`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct WatchInput {
    /// Minutes between registry checks, 5 to 1440.
    pub interval_minutes: u32,
    /// Redeploy only inside this daily window, `HH:MM-HH:MM` UTC.
    #[serde(default)]
    pub window: Option<String>,
}

/// Body of `POST /services/{id}/convert-to-stack`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ConvertInput {
    /// Stack name (default: the service's name).
    #[serde(default)]
    pub name: Option<String>,
    /// Node the stack is created on (default: the one node the service is
    /// placed on).
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub server_id: Option<ServerId>,
    /// Only show the compose file and the variable names; create nothing.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dry_run: bool,
}

/// Body of `POST /services/{id}/node-check`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NodeCheckInput {
    /// The nodes to ask, at most 100.
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub server_ids: Vec<ServerId>,
}

/// Body of `PUT /services/{id}/traffic`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TrafficInput {
    /// Send no requests to a copy whose node reports it unhealthy, while
    /// another copy is healthy.
    pub take_out_unhealthy: bool,
}

/// A new node count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ScaleInput {
    /// Nodes the service runs on (one copy per node), 1 to 1000.
    pub replicas: u32,
}

#[cfg(test)]
mod tests;
