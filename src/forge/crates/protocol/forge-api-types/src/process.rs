//! Processes: the bodies of ending a process and changing its priority.

use serde::{Deserialize, Serialize};

/// Body of `POST /servers/{id}/processes/{pid}/signal`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SignalInput {
    /// The process's `started` value from the list (seconds since the epoch).
    /// The node refuses when the PID now belongs to another process.
    pub start_time: u64,
    /// Linux: `term`, `kill`, `hup` or `int`. Windows: `term` (End task, asks
    /// the process to close) or `kill` (End process, forced).
    pub signal: String,
    /// The process's descendants too, after the process itself.
    #[serde(default)]
    pub tree: bool,
}

/// Body of `POST /servers/{id}/processes/{pid}/priority`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PriorityInput {
    /// The process's `started` value from the list (seconds since the epoch).
    pub start_time: u64,
    /// Linux: the nice value, -20 (highest priority) to 19.
    #[serde(default)]
    pub nice: Option<i32>,
    /// Windows: `idle`, `below_normal`, `normal`, `above_normal` or `high`.
    #[serde(default)]
    pub class: Option<String>,
}

#[cfg(test)]
mod tests;
