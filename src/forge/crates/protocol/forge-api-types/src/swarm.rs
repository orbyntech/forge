//! Docker Swarm: the bodies of joining a node to a swarm and deploying a
//! stack to it.

use forge_core::ServerId;
use forge_core::swarm::MemberRole;
use serde::{Deserialize, Serialize};

/// Body of `POST /clusters/{id}/swarm/members`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct JoinInput {
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub server_id: ServerId,
    /// `manager` or `worker`; the first node is always a manager.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub role: MemberRole,
    /// IP address or interface other nodes reach this one on.
    #[serde(default)]
    pub advertise_addr: Option<String>,
    /// Overlay address pools (CIDR), first node only.
    #[serde(default)]
    pub default_addr_pool: Vec<String>,
    /// Lock manager keys at rest, first node only.
    #[serde(default)]
    pub autolock: bool,
}

/// Body of `POST /stacks/{id}/swarm/deploy`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SwarmDeployInput {
    /// Revision to deploy (default: the latest). An older one rolls back.
    #[serde(default)]
    pub revision: Option<i64>,
}

#[cfg(test)]
mod tests;
