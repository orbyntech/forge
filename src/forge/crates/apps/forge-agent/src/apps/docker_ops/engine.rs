//! Engine API calls for images, volumes and networks: query encoding, registry transfers and the bridge.

use std::path::Path;
use std::time::Duration;

use serde_json::Value;

use crate::apps::error::AppsError;
use crate::docker::{SOCKET, call_with_registry_auth, docker_error};
use crate::error::AgentResult;

pub(super) const QUICK: Duration = Duration::from_secs(30);
/// Pulls, pushes and prunes move layers.
pub(super) const SLOW: Duration = Duration::from_secs(15 * 60);
pub(super) const MAX_EVENTS: usize = 1000;
/// Empty registry credentials: Docker wants the header on a push.
pub(super) const NO_AUTH: &str = "e30=";

/// Percent-encodes a query value (RFC 3986 unreserved characters stay).
pub(crate) fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}

pub(crate) async fn call(
    method: &str,
    path: &str,
    body: Option<&Value>,
    auth: Option<&str>,
    timeout: Duration,
) -> AgentResult<Value> {
    let (status, bytes) = call_with_registry_auth(Path::new(SOCKET), method, path, body, auth, timeout).await?;
    if !(200..300).contains(&status) && status != 304 {
        return Err(docker_error(status, &bytes));
    }

    let text = String::from_utf8_lossy(&bytes);

    // Pulls and pushes stream JSON lines: an error can arrive mid-stream.
    if let Some(err) = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find_map(|v| v["error"].as_str().map(str::to_owned))
    {
        return Err(AppsError::DockerStream { error: err }.into());
    }

    // Some answers are empty or JSON lines; the summary below reads JSON only.
    Ok(serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

/// The Engine's version string, or `None` without a reachable Docker.
pub async fn engine_version() -> Option<String> {
    if !Path::new(SOCKET).exists() {
        return None;
    }

    match get("/version").await {
        Ok(v) => v["Version"].as_str().map(str::to_owned),
        Err(e) => {
            tracing::debug!(error = %e, "reading the Docker version failed");
            None
        }
    }
}

/// The default bridge network's private IPv4 gateway (`docker0`), where the
/// log listener binds for containers. `None` without Docker.
pub async fn bridge_gateway() -> Option<std::net::Ipv4Addr> {
    bridge().await.map(|b| b.gateway)
}

/// The default bridge network: its interface (`docker0` unless Docker was
/// configured otherwise) and private IPv4 gateway. `None` without Docker.
pub async fn bridge() -> Option<crate::fabric::host_firewall::Bridge> {
    if !Path::new(SOCKET).exists() {
        return None;
    }

    let v = get("/networks/bridge").await.ok()?;

    bridge_of(&v)
}

/// [`bridge`] from Docker's `/networks/bridge` answer.
#[must_use]
pub fn bridge_of(v: &Value) -> Option<crate::fabric::host_firewall::Bridge> {
    let gateway = v
        .pointer("/IPAM/Config")?
        .as_array()?
        .iter()
        .filter_map(|c| c["Gateway"].as_str()?.parse::<std::net::Ipv4Addr>().ok())
        .find(std::net::Ipv4Addr::is_private)?;
    let iface = v
        .pointer("/Options/com.docker.network.bridge.name")
        .and_then(Value::as_str)
        .filter(|n| {
            !n.is_empty()
                && n.len() <= 15
                && n.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
        .unwrap_or("docker0")
        .to_owned();

    Some(crate::fabric::host_firewall::Bridge { iface, gateway })
}

pub(crate) async fn get(path: &str) -> AgentResult<Value> {
    call("GET", path, None, None, QUICK).await
}

/// Streams a pull or push, keeping only the last error line.
pub(super) async fn transfer(method: &str, path: &str, auth: Option<&str>) -> AgentResult<()> {
    let mut last_error: Option<String> = None;
    crate::docker::call_lines(method, path, auth, SLOW, |line| {
        if let Some(e) = serde_json::from_str::<Value>(line).ok().and_then(|v| v["error"].as_str().map(str::to_owned)) {
            last_error = Some(e);
        }
    })
    .await?;

    match last_error {
        Some(error) => Err(AppsError::DockerStream { error }.into()),
        None => Ok(()),
    }
}
