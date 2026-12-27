//! Building the helper's answers: data, capabilities and host facts.

use std::io::Write;

use forge_agent::error::AgentError;
use forge_agent::helper::{HelperCapabilities, HelperResponse};

pub(crate) fn respond(r: &HelperResponse) {
    let mut out = std::io::stdout().lock();
    let _ = writeln!(out, "{}", serde_json::to_string(r).unwrap_or_else(|_| "{\"ok\":false}".into()));
}

/// The `Capabilities` answer: what `serve` can do as it runs now (`own`:
/// container shells, recording commands) and what this host can.
pub(super) async fn capabilities(own: HelperCapabilities) -> HelperResponse {
    let caps = HelperCapabilities {
        self_update: forge_agent::updates::self_update::capability().await,
        docker_version: docker_version().await,
        log_listener_blocked: listener_blocked().await,
        ..own
    };
    data(serde_json::to_value(caps).map_err(AgentError::from))
}

/// The Docker Engine version, for the `docker_version` fact (the server
/// retries the cluster container network when it changes).
#[cfg(unix)]
async fn docker_version() -> Option<String> {
    forge_agent::apps::docker_ops::engine_version().await
}

#[cfg(not(unix))]
async fn docker_version() -> Option<String> {
    None
}

/// Whether the host firewall keeps containers from the log listener.
#[cfg(unix)]
async fn listener_blocked() -> Option<String> {
    let bridge = forge_agent::apps::docker_ops::bridge().await?;

    forge_agent::fabric::host_firewall::problem(&bridge, forge_agent::telemetry::log_listener::PORT).await
}

#[cfg(not(unix))]
async fn listener_blocked() -> Option<String> {
    None
}

pub(super) fn data(r: Result<serde_json::Value, impl Into<String>>) -> HelperResponse {
    match r {
        Ok(d) => ok_data(d),
        Err(e) => HelperResponse::failed(e),
    }
}

/// A successful answer carrying `d`.
pub(super) fn ok_data(d: serde_json::Value) -> HelperResponse {
    HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: Some(d) }
}
