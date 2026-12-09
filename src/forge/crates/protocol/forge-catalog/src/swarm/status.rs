//! What swarm operations report: status, tokens, tasks, services, networks
//! and nodes.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::*;

/// What [`SwarmOp::Status`] reports.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmStatus {
    /// Docker Engine answers on the node.
    pub docker: bool,
    /// `inactive`, `pending`, `active`, `error` or `locked` (Docker's
    /// `LocalNodeState`).
    pub state: String,
    pub swarm_id: Option<String>,
    pub node_id: Option<String>,
    /// The node is a manager.
    pub manager: bool,
    /// Address the node advertises.
    pub node_addr: Option<String>,
    /// Managers the node knows (`ip:port`).
    pub managers: Vec<String>,
}

/// Join tokens (managers only). Secret: sealed at rest, never logged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JoinTokens {
    pub worker: String,
    pub manager: String,
}

/// One task of a service.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmTask {
    pub id: String,
    pub node_id: String,
    /// Replica number (replicated mode).
    pub slot: u64,
    /// `running`, `starting`, `failed`, `shutdown`, …
    pub state: String,
    pub desired_state: String,
    pub error: String,
    pub image: String,
    /// Fingerprint of the definition this task runs (`forge.spec`).
    #[serde(default)]
    pub spec: String,
    /// RFC 3339 time of the last state change.
    pub updated_at: String,
}

/// A service as a manager reports it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmServiceStatus {
    pub exists: bool,
    pub id: String,
    /// Docker service name (task containers are `<name>.<replica>.<task>`).
    #[serde(default)]
    pub name: String,
    /// `replicated` or `global`.
    pub mode: String,
    /// Replicas asked for (replicated mode).
    pub desired: u64,
    pub running: u64,
    /// Running tasks of the current definition (see `spec`).
    #[serde(default)]
    pub running_current: u64,
    /// Fingerprint of the service's current definition.
    #[serde(default)]
    pub spec: String,
    /// Rolling update: `updating`, `completed`, `paused`, `rollback_started`,
    /// `rollback_completed`, … (empty before the first update).
    pub update_state: String,
    pub update_message: String,
    pub image: String,
    pub tasks: Vec<SwarmTask>,
}

/// Resources of one Swarm task container on a node, sampled now.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TaskStat {
    pub task_id: String,
    /// Docker service name.
    pub service: String,
    /// Percent of one CPU (100 = one core busy).
    pub cpu_percent: f64,
    pub memory_bytes: u64,
    /// The container's memory limit (0: none).
    pub memory_limit: u64,
}

/// A network as a manager sees it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmNetwork {
    pub id: String,
    pub name: String,
    /// `overlay`, `bridge`, …
    pub driver: String,
    /// `swarm` or `local`.
    pub scope: String,
    pub subnets: Vec<String>,
    pub encrypted: bool,
    pub attachable: bool,
    /// The routing-mesh network.
    pub ingress: bool,
    /// Made by Forge (environment networks, the shared network, stack networks).
    pub managed: bool,
    /// Swarm services attached to it (Docker names).
    pub services: Vec<String>,
}

/// One node as a manager sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SwarmNode {
    pub id: String,
    pub hostname: String,
    pub role: SwarmRole,
    pub availability: Availability,
    /// `ready`, `down`, `disconnected` or `unknown`.
    pub state: String,
    pub addr: String,
    /// `reachable`, `unreachable` or empty for workers.
    pub manager_status: String,
    pub leader: bool,
    pub engine_version: String,
    pub labels: BTreeMap<String, String>,
}
