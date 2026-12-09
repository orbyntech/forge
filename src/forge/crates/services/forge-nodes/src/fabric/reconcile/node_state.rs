//! A node's reconcile state inside the fabric record, its schedule and
//! back-off.

use std::collections::BTreeMap;

use forge_core::model::FabricRecord;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

pub use forge_catalog::fabric::{NETWORK_FAILED, NETWORK_OK, NETWORK_UNSUPPORTED, NETWORK_WAITING_BLOCK};

/// A healthy node is re-applied this often.
pub(super) const RECHECK_MS: i64 = 10 * 60 * 1000;
const MAX_BACKOFF_MS: i64 = 15 * 60 * 1000;

/// Reconcile state of one node (inside `status.nodes`).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct NodeState {
    /// `pending`, `ok`, `waiting` (peers without keys), `retrying`, `failed`.
    pub state: String,
    #[serde(default)]
    pub step: Option<String>,
    #[serde(default)]
    pub error: Option<String>,
    #[serde(default)]
    pub attempts: u32,
    #[serde(default)]
    pub next_at: i64,
    #[serde(default)]
    pub checked_at: i64,
    #[serde(default)]
    pub public_key: Option<String>,
    /// Hash of the last config applied.
    #[serde(default)]
    pub applied: Option<String>,
    #[serde(default)]
    pub unreachable: Vec<String>,
    /// Peers left out of the last plan because they had no key yet.
    #[serde(default)]
    pub missing_keys: Vec<String>,
    #[serde(default)]
    pub relay: bool,
    /// The node's cluster container network (D-172):
    /// `ok`, `unsupported` (old or missing Docker; not retried with
    /// back-off), `waiting for a block`, or `None` before the first try and
    /// on Windows nodes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network: Option<String>,
    /// Why the container network is not `ok`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub network_error: Option<String>,
    /// Docker version the node reported with its last network answer (or
    /// its `docker_version` fact when the network was refused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docker_version: Option<String>,
}

/// Whether an `unsupported` container network should be tried again now
/// because the node reports a different Docker version than when refused.
pub(super) fn docker_changed(ns: &NodeState, fact: Option<&str>) -> bool {
    ns.network.as_deref() == Some(NETWORK_UNSUPPORTED) && fact.is_some() && fact != ns.docker_version.as_deref()
}

/// Whether a node needs a step now: its time has come, or a peer it was
/// planned without has reported its key since.
pub(super) fn due(ns: &NodeState, states: &BTreeMap<String, NodeState>, now: i64) -> bool {
    now >= ns.next_at || ns.missing_keys.iter().any(|m| states.get(m).is_some_and(|s| s.public_key.is_some()))
}

/// The wait before retrying a node that failed `attempts` times in a row.
pub(super) fn backoff_ms(attempts: u32) -> i64 {
    (30_000_i64 << attempts.saturating_sub(1).min(10)).min(MAX_BACKOFF_MS)
}

/// FNV-1a of `s`: the hash of an applied config, stable across restarts.
pub(super) fn fnv(s: &str) -> String {
    let h = s.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));
    format!("{h:016x}")
}

/// The node states in a fabric's status (none when unreadable).
pub fn node_states(status: &Value) -> BTreeMap<String, NodeState> {
    status.get("nodes").cloned().and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// Mark nodes for an immediate retry (all, or one).
pub fn reset(rec: &mut FabricRecord, only: Option<&str>) {
    let mut states = node_states(&rec.status);

    for (id, s) in &mut states {
        if only.is_none_or(|o| o == id) {
            s.next_at = 0;
            s.attempts = 0;

            if s.state == "failed" {
                s.state = "retrying".into();
            }
        }
    }

    if !rec.status.is_object() {
        rec.status = json!({});
    }

    rec.status["nodes"] = serde_json::to_value(states).unwrap_or(json!({}));
}

#[cfg(test)]
mod tests;
