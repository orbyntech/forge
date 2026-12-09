//! The helper request and answer: settings, lines, batches and samples.

use std::collections::{BTreeMap, HashMap};

use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};

/// The agent's poll: node settings plus the batch to acknowledge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TelemetryRequest {
    pub enabled: bool,
    /// A container name, or `key=value` for a label.
    #[serde(default)]
    pub exclude: Vec<String>,
    /// The `forge.app` labels of the services whose logs are collected;
    /// `None` collects the logs of every container and service.
    #[serde(default)]
    pub log_apps: Option<Vec<String>>,
    /// Adopted containers of those services, by container name, with the
    /// `forge.app` label their lines get (they have none of their own).
    #[serde(default)]
    pub adopted: BTreeMap<String, String>,
    /// The `seq` the server stored; 0 for none.
    #[serde(default)]
    pub ack: u64,
}

impl TelemetryRequest {
    pub fn validate(&self) -> AgentResult<()> {
        use forge_proto::messages::{MAX_CONTAINER_EXCLUDES, MAX_CONTAINER_FIELD_BYTES};

        if self.exclude.len() > MAX_CONTAINER_EXCLUDES {
            return Err(AgentError::invalid(format!("at most {MAX_CONTAINER_EXCLUDES} exclude entries")));
        }

        if self.exclude.iter().any(|e| e.is_empty() || e.len() > MAX_CONTAINER_FIELD_BYTES) {
            return Err(AgentError::invalid("an exclude entry is 1 to 256 bytes"));
        }

        Ok(())
    }
}

/// Output stream of a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Stream {
    Stdout,
    Stderr,
}

/// The labels Forge attributes a container by.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Labels {
    #[serde(default)]
    pub forge_app: String,
    #[serde(default)]
    pub forge_stack: String,
    #[serde(default)]
    pub compose_project: String,
    #[serde(default)]
    pub compose_service: String,
}

impl Labels {
    /// The four labels out of a container's label map.
    #[must_use]
    pub fn from_map(m: &HashMap<String, String>) -> Self {
        let get = |k: &str| m.get(k).cloned().unwrap_or_default();
        Self {
            forge_app: get("forge.app"),
            forge_stack: get(forge_catalog::stacks::STACK_LABEL),
            compose_project: get("com.docker.compose.project"),
            compose_service: get("com.docker.compose.service"),
        }
    }
}

/// What a line or sample says about its container.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Meta {
    /// Short (12 hex digits) id.
    pub id: String,
    pub name: String,
    pub image: String,
    pub labels: Labels,
}

/// One collected line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Line {
    pub container: Meta,
    pub stream: Stream,
    /// Docker's timestamp, epoch nanoseconds.
    pub ts_ns: i64,
    pub line: String,
}

/// Lines handed to the agent; sent again until acknowledged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Batch {
    pub seq: u64,
    pub lines: Vec<Line>,
    /// Lines dropped since the previous batch (buffer full).
    pub dropped: u64,
}

/// One container's resources.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    pub container: Meta,
    pub cpu_percent: f32,
    pub mem_used: u64,
    pub mem_limit: u64,
    pub rx_per_sec: u64,
    pub tx_per_sec: u64,
    pub read_per_sec: u64,
    pub write_per_sec: u64,
    pub restarts: u32,
}

/// The helper's answer.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct TelemetryResponse {
    pub batch: Option<Batch>,
    /// The latest per-minute samples, once.
    #[serde(default)]
    pub samples: Vec<Sample>,
    /// The Docker bridge network's gateway address (`docker0`), where the
    /// agent's log listener also binds for containers (D-142). Absent
    /// without Docker or from an older helper.
    #[serde(default)]
    pub bridge_gateway: Option<std::net::IpAddr>,
}

/// The short (12 character) form of a container id.
#[must_use]
pub fn short_id(id: &str) -> String {
    id.chars().take(12).collect()
}
