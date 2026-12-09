//! Limits, the parsed types and their defaults.

use std::collections::BTreeMap;

use forge_core::model::NodeFailurePolicy;
use serde::{Deserialize, Serialize};

use crate::apps::{HealthCheck, Runtime};
use crate::console_link::ConsoleLink;
use crate::container_opts::ContainerOptions;
use crate::deploy::DocError;
use crate::placement::{Count, Rules};
use crate::secret_files::FileRef;
use crate::swarm_service::{ServiceMode, UpdatePolicy};

/// Most services one file may hold.
pub const MAX_SERVICES: usize = 100;
/// The key of [`Orchestration`] in a stored service spec.
pub const SPEC_KEY: &str = "orchestration";
/// Why a top-level secret or config with `file:` (or inline content) is refused.
pub const FILE_REFUSED: &str = "the server never reads files: store the value as a credential vault item and declare it `external: true` (with `name: <vault item>` when the names differ)";

pub(crate) type Res<T> = Result<T, DocError>;

pub(crate) fn err(path: &str, message: impl Into<String>) -> DocError {
    DocError::new(path, message)
}

/// A parsed services file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServicesFile {
    /// Top-level `name`, if set.
    pub name: Option<String>,
    /// The services, a service after the ones it `depends_on`.
    pub services: Vec<FileService>,
}

/// One entry under `services:`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileService {
    pub name: String,
    pub runtime: Runtime,
    pub spec: NativeSpec,
    /// Plain environment variables, in file order.
    pub env: Vec<(String, String)>,
    pub orchestration: Orchestration,
    /// `x-forge.on_node_failure`.
    pub on_node_failure: Option<NodeFailurePolicy>,
    /// `x-forge.mesh: false` opts out of the cluster container network.
    pub mesh: Option<bool>,
    /// `x-forge.console`: where the service serves its web console.
    pub console: Option<ConsoleLink>,
}

/// The runtime fields of a service a file sets. Field names are the ones
/// of the stored service spec, so a stored spec reads back into it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NativeSpec {
    #[serde(default)]
    pub image: String,
    /// Run through `/bin/sh -c` (containers) or `exec`-ed (native).
    #[serde(default)]
    pub command: String,
    /// Words separated by spaces.
    #[serde(default)]
    pub entrypoint: String,
    #[serde(default)]
    pub working_dir: String,
    /// Native services: the port the app listens on.
    #[serde(default)]
    pub listen_port: Option<u16>,
    /// `[ip:]host:container[/udp]`.
    #[serde(default)]
    pub ports: Vec<String>,
    /// `source:/target[:ro]`.
    #[serde(default)]
    pub volumes: Vec<String>,
    #[serde(default)]
    pub cpu_millis: u32,
    #[serde(default)]
    pub memory_mb: u32,
    #[serde(default)]
    pub user: String,
    #[serde(default)]
    pub hostname: String,
    #[serde(default)]
    pub labels: Vec<(String, String)>,
    /// `name:ipv4`.
    #[serde(default)]
    pub extra_hosts: Vec<String>,
    #[serde(default)]
    pub healthcheck: Option<HealthCheck>,
    #[serde(default)]
    pub stop_timeout_secs: u32,
    #[serde(default)]
    pub read_only: bool,
    /// The older restart flag; `restart_policy` wins when set.
    #[serde(default = "yes")]
    pub restart: bool,
    #[serde(flatten)]
    pub options: ContainerOptions,
    /// Secret and config files: references to vault items, never values (D-179).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secret_files: Vec<FileRef>,
}

impl Default for NativeSpec {
    fn default() -> Self {
        Self {
            image: String::new(),
            command: String::new(),
            entrypoint: String::new(),
            working_dir: String::new(),
            listen_port: None,
            ports: Vec::new(),
            volumes: Vec::new(),
            cpu_millis: 0,
            memory_mb: 0,
            user: String::new(),
            hostname: String::new(),
            labels: Vec::new(),
            extra_hosts: Vec::new(),
            healthcheck: None,
            stop_timeout_secs: 0,
            read_only: false,
            restart: true,
            options: ContainerOptions::default(),
            secret_files: Vec::new(),
        }
    }
}

pub(crate) const fn yes() -> bool {
    true
}

pub(crate) const fn one() -> u32 {
    1
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
pub(crate) fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Where and how a file-managed service runs, stored in its spec under
/// [`SPEC_KEY`]. One copy per node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Orchestration {
    #[serde(default)]
    pub mode: ServiceMode,
    /// Nodes in replicated mode (`deploy.replicas`).
    #[serde(default = "one")]
    pub replicas: u32,
    /// `node.hostname==…` / `node.id==…`: only these nodes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
    /// `node.labels.<key>==<value>`: node tags a node must have.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub node_tags: BTreeMap<String, String>,
    /// `preferences: - spread: node.labels.<key>`: the tag key.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<String>,
    /// `deploy.resources.reservations.cpus`, thousandths of a core.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reserve_cpu_millis: u32,
    /// `deploy.resources.reservations.memory`, MiB.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub reserve_memory_mb: u32,
    /// `deploy.update_config`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update: Option<UpdatePolicy>,
    /// `deploy.rollback_config`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rollback: Option<UpdatePolicy>,
    /// `depends_on`: services applied (and deployed) before this one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<String>,
}

impl Default for Orchestration {
    fn default() -> Self {
        Self {
            mode: ServiceMode::Replicated,
            replicas: 1,
            nodes: Vec::new(),
            node_tags: BTreeMap::new(),
            spread: None,
            reserve_cpu_millis: 0,
            reserve_memory_mb: 0,
            update: None,
            rollback: None,
            depends_on: Vec::new(),
        }
    }
}

impl Orchestration {
    /// The placer's rules for this service.
    #[must_use]
    pub fn rules(&self) -> Rules<'_> {
        Rules {
            nodes: &self.nodes,
            tags: &self.node_tags,
            count: match self.mode {
                ServiceMode::Global => Count::Global,
                ServiceMode::Replicated => Count::Replicas(self.replicas),
            },
            spread: self.spread.as_deref(),
            reserve_cpu_millis: self.reserve_cpu_millis,
            reserve_memory_mb: self.reserve_memory_mb,
        }
    }
}
