//! The helper's socket, answers and request size limit.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Unix socket served by `forge-agent-helper serve` (root). Only root and the
/// `forge-agent` user may connect.
pub const SOCKET: &str = "/run/forge-agent-helper.sock";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelperResponse {
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub state: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Tail of the recipe's output (package requests).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// The package's env file with secret values redacted.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<BTreeMap<String, String>>,
    /// Structured result (container operations).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<serde_json::Value>,
}

/// The helper's `Capabilities` answer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelperCapabilities {
    /// Container shells: only with a pinned helper (D-114).
    #[serde(default)]
    pub container_exec: bool,
    /// Records the commands of terminals Forge opens (D-325).
    #[serde(default)]
    pub command_log: bool,
    /// Self-update on this host; `None` from older helpers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub self_update: Option<forge_proto::facts::SelfUpdateCapability>,
    /// Docker Engine version; `None` without Docker or from older helpers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub docker_version: Option<String>,
    /// Why containers cannot reach the node's log listener through the host
    /// firewall; `None` when they can (or without Docker).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub log_listener_blocked: Option<String>,
}

impl HelperResponse {
    #[must_use]
    pub fn failed(error: impl Into<String>) -> Self {
        Self { ok: false, state: None, error: Some(error.into()), output: None, details: None, data: None }
    }
}

/// Largest request line the helper accepts. It must hold a base64 upload
/// chunk or editor save (256 KiB of data), and a compose file (512 KiB of
/// YAML, as JSON) with its `.env`.
pub const MAX_REQUEST_BYTES: usize = 4 * 1024 * 1024;

const _: () = assert!(
    MAX_REQUEST_BYTES
        > 2 * (forge_catalog::stacks::MAX_COMPOSE_BYTES + forge_catalog::stacks::MAX_ENV_BYTES)
            + forge_core::files::MAX_CHUNK_BYTES.div_ceil(3) * 4
);
