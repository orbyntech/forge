//! JSON answers of the Engine API, its errors, and container logs.

use std::time::Duration;

use serde_json::Value;

use crate::error::{AgentError, AgentResult};

use super::{call, call_with, call_with_registry_auth, demux};

pub(super) const LOG_LIMIT: usize = 256 * 1024;

/// The error for a value Docker's answer should have carried (`what`:
/// "service id", "swarm version" and the like).
pub(crate) fn unreported(what: &str) -> AgentError {
    AgentError::failed(format!("Docker did not report the {what}"))
}

/// The error for a failed Engine API call: Docker's message and the status.
pub(crate) fn docker_error(status: u16, body: &[u8]) -> AgentError {
    let msg = serde_json::from_slice::<Value>(body)
        .ok()
        .and_then(|v| v.get("message").and_then(Value::as_str).map(str::to_owned))
        .unwrap_or_else(|| String::from_utf8_lossy(body).trim().to_owned());
    let text = format!("Docker: {msg} (HTTP {status})");

    match status {
        404 => AgentError::NotFound(text),
        409 => AgentError::Exists(text),
        _ => AgentError::Tool(text),
    }
}

/// The stop timeout in a container's inspect answer: how long Docker waits
/// between the stop signal and the kill. Zero when it has none of its own.
pub(crate) fn stop_grace(inspect: &Value) -> Duration {
    let longest = u64::from(forge_catalog::apps::MAX_STOP_TIMEOUT_SECS);
    let secs = inspect.pointer("/Config/StopTimeout").and_then(Value::as_u64);

    secs.map_or(Duration::ZERO, |s| Duration::from_secs(s.min(longest)))
}

pub(super) async fn json_call(method: &str, path: &str, timeout: Duration) -> AgentResult<Value> {
    let (status, body) = call(method, path, timeout).await?;
    if !(200..300).contains(&status) && status != 304 {
        return Err(docker_error(status, &body));
    }

    if body.is_empty() { Ok(Value::Null) } else { serde_json::from_slice(&body).map_err(AgentError::from) }
}

/// Calls the Engine API with an optional JSON body; 404 is reported as `Ok(None)`.
pub async fn api(method: &str, path: &str, body: Option<&Value>, timeout: Duration) -> AgentResult<Option<Value>> {
    let (status, bytes) = call_with(method, path, body, timeout).await?;

    api_answer(status, &bytes)
}

/// [`api`] without a body on the socket at `socket`, with Docker's
/// `X-Registry-Auth` header when `registry_auth` is set (a pull from a
/// private registry). The value is a credential: never logged.
pub(crate) async fn api_with_registry_auth(
    socket: &std::path::Path,
    method: &str,
    path: &str,
    registry_auth: Option<&str>,
    timeout: Duration,
) -> AgentResult<Option<Value>> {
    let (status, bytes) = call_with_registry_auth(socket, method, path, None, registry_auth, timeout).await?;

    api_answer(status, &bytes)
}

/// What [`api`] makes of Docker's answer: 404 is `Ok(None)`, other errors
/// (also one that arrives mid-stream) are `Err`.
pub(super) fn api_answer(status: u16, bytes: &[u8]) -> AgentResult<Option<Value>> {
    if status == 404 {
        return Ok(None);
    }

    if !(200..300).contains(&status) && status != 304 {
        return Err(docker_error(status, bytes));
    }

    // Pulls stream JSON lines; surface an error that arrives mid-stream.
    let text = String::from_utf8_lossy(bytes);
    if let Some(err) = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .find_map(|v| v["error"].as_str().map(str::to_owned))
    {
        return Err(AgentError::failed(format!("Docker: {err}")));
    }

    Ok(Some(serde_json::from_slice(bytes).unwrap_or(Value::Null)))
}

/// Last `tail` log lines of a container, demultiplexed.
pub async fn logs(name: &str, tail: u32) -> AgentResult<String> {
    let (status, body) = call(
        "GET",
        &format!("/containers/{name}/logs?stdout=1&stderr=1&timestamps=1&tail={tail}"),
        Duration::from_secs(30),
    )
    .await?;

    if status != 200 {
        return Err(docker_error(status, &body));
    }

    Ok(demux(&body))
}

/// Logs written in `[since, until)` (Unix seconds, fractional), timestamped.
/// `Ok(None)` when the container does not exist (stopped and removed).
pub async fn logs_window(name: &str, since: f64, until: f64) -> AgentResult<Option<String>> {
    let (status, body) = call(
        "GET",
        &format!("/containers/{name}/logs?stdout=1&stderr=1&timestamps=1&since={since:.6}&until={until:.6}"),
        Duration::from_secs(15),
    )
    .await?;

    match status {
        200 => Ok(Some(demux(&body))),
        404 => Ok(None),
        _ => Err(docker_error(status, &body)),
    }
}
