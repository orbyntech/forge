//! The swarm operations a node runs ([`SwarmOp`]) and the values they carry.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Registry credentials as Docker's `X-Registry-Auth` value: never printed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RegistryAuth(pub String);

impl std::fmt::Debug for RegistryAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("RegistryAuth(***)")
    }
}

impl RegistryAuth {
    /// Base64url text, bounded.
    #[must_use]
    pub fn valid(&self) -> bool {
        self.0.len() <= 16 * 1024
            && self.0.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'=' | b'+' | b'/'))
    }
}

/// Docker's default swarm management port.
pub const DEFAULT_PORT: u16 = 2377;
pub(super) const MAX_LABELS: usize = 64;
pub(super) const MAX_POOLS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SwarmRole {
    Manager,
    Worker,
}

impl SwarmRole {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Manager => "manager",
            Self::Worker => "worker",
        }
    }
}

/// Whether the swarm schedules tasks on a node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// Tasks run here.
    Active,
    /// No new tasks; running ones stay.
    Pause,
    /// Tasks move to other nodes.
    Drain,
}

impl Availability {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Pause => "pause",
            Self::Drain => "drain",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum SwarmOp {
    Status {},
    Init {
        /// Address or interface other nodes reach this manager on; `None`
        /// lets Docker choose (works when the node has one address).
        #[serde(default)]
        advertise_addr: Option<String>,
        #[serde(default = "default_port")]
        port: u16,
        /// Address pools for overlay networks (CIDR); empty: Docker's default.
        #[serde(default)]
        default_addr_pool: Vec<String>,
        /// Lock managers' keys at rest; unlocking after a restart needs the key.
        #[serde(default)]
        autolock: bool,
    },
    Join {
        /// Managers to contact (`ip:port`).
        remote_addrs: Vec<String>,
        join_token: String,
        #[serde(default)]
        advertise_addr: Option<String>,
    },
    Leave {
        /// Needed for the last manager, which dissolves the swarm.
        #[serde(default)]
        force: bool,
    },
    JoinTokens {},
    RotateTokens {
        #[serde(default)]
        worker: bool,
        #[serde(default)]
        manager: bool,
    },
    Nodes {},
    NodeUpdate {
        node_id: String,
        #[serde(default)]
        role: Option<SwarmRole>,
        #[serde(default)]
        availability: Option<Availability>,
        /// Replaces the node's labels when present.
        #[serde(default)]
        labels: Option<BTreeMap<String, String>>,
    },
    NodeRemove {
        node_id: String,
        #[serde(default)]
        force: bool,
    },
    /// Creates the encrypted overlay network an environment's services share.
    EnsureNetwork {
        environment_id: String,
    },
    /// Creates the service, or updates it to `def`. An existing service is
    /// updated only when it carries the same Forge service id.
    ServiceApply {
        def: Box<crate::swarm_service::ServiceDef>,
        /// Docker's `X-Registry-Auth` for a private image, passed on to the
        /// nodes that run the tasks (`--with-registry-auth`).
        #[serde(default)]
        registry_auth: Option<RegistryAuth>,
    },
    ServiceStatus {
        service_id: String,
        #[serde(default)]
        slot: String,
    },
    ServiceScale {
        service_id: String,
        #[serde(default)]
        slot: String,
        replicas: u32,
    },
    /// Replaces every task with the same spec (`--force`).
    ServiceRestart {
        service_id: String,
        #[serde(default)]
        slot: String,
    },
    /// Back to the previous spec.
    ServiceRollback {
        service_id: String,
        #[serde(default)]
        slot: String,
    },
    ServiceRemove {
        service_id: String,
        #[serde(default)]
        slot: String,
    },
    ServiceLogs {
        service_id: String,
        #[serde(default)]
        slot: String,
        #[serde(default = "default_tail")]
        tail: u32,
    },
    /// Creates the swarm's shared, attachable, encrypted overlay
    /// ([`crate::swarm_stack::SHARED_NETWORK`]) when it is missing.
    EnsureSharedNetwork {},
    /// The swarm's networks with subnets and attached services.
    Networks {},
    /// `docker stack deploy` of a checked stack (D-171).
    StackDeploy {
        part: Box<crate::swarm_stack::SwarmStackPart>,
    },
    /// The services and tasks of a stack namespace.
    StackStatus {
        namespace: String,
    },
    /// `docker stack rm`.
    StackRemove {
        namespace: String,
    },
    /// Scale, restart or roll back one service of a stack.
    StackServiceAction {
        namespace: String,
        service: String,
        action: StackServiceAction,
    },
    /// The last lines of one stack service's logs (all tasks).
    StackServiceLogs {
        namespace: String,
        service: String,
        #[serde(default = "default_tail")]
        tail: u32,
    },
    /// CPU and memory of every Swarm task container on this node (any
    /// node, not only managers).
    TaskStats {},
    /// The swarm's secrets or configs (never their values).
    Objects {
        kind: crate::swarm_stack::ObjectKind,
    },
    /// Creates version `version` of a Forge secret or config.
    ObjectCreate {
        kind: crate::swarm_stack::ObjectKind,
        name: String,
        version: u32,
        data: ObjectData,
    },
    /// Removes one version (by its Docker name) that Forge made.
    ObjectRemove {
        kind: crate::swarm_stack::ObjectKind,
        docker_name: String,
    },
}

/// What [`SwarmOp::StackServiceAction`] does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum StackServiceAction {
    Scale {
        replicas: u32,
    },
    /// Replaces every task (`--force`), following the update config.
    Restart,
    /// Back to the service's previous spec.
    Rollback,
}

/// A secret or config value, base64-encoded: never printed.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ObjectData(pub String);

impl std::fmt::Debug for ObjectData {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ObjectData(***)")
    }
}

const fn default_tail() -> u32 {
    200
}

const fn default_port() -> u16 {
    DEFAULT_PORT
}
