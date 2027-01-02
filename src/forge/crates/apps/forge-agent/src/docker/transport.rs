//! HTTP calls over the Docker socket: plain, with registry auth, line streams and raw streams.

use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::Request;
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde_json::Value;

use crate::error::{AgentError, AgentResult};

use super::docker_error;

/// The Docker Engine socket.
pub const SOCKET: &str = "/var/run/docker.sock";
const MAX_BODY: usize = 8 * 1024 * 1024;

/// The Engine API version of every call.
const API: &str = "v1.43";

/// The first version that keeps a health check's start interval (Engine
/// 25). An older one drops the field without a word.
const API_START_INTERVAL: &str = "v1.44";

/// The API version to send `body` with: [`API`], unless it sets a start
/// interval and the engine is new enough to keep it.
async fn api_for(socket: &std::path::Path, body: Option<&Value>) -> &'static str {
    let sets = |b: &Value| {
        ["/Healthcheck/StartInterval", "/TaskTemplate/ContainerSpec/Healthcheck/StartInterval"]
            .iter()
            .any(|p| b.pointer(p).and_then(Value::as_u64).is_some_and(|n| n > 0))
    };

    if !body.is_some_and(sets) {
        return API;
    }

    // Boxed: this is a call made by a call.
    let answer = Box::pin(call_at(socket, "GET", "/version", None, Duration::from_secs(10))).await;

    let minor = answer
        .ok()
        .and_then(|(_, b)| serde_json::from_slice::<Value>(&b).ok())
        .and_then(|v| v["ApiVersion"].as_str()?.strip_prefix("1.")?.parse::<u32>().ok());

    if minor.is_some_and(|m| m >= 44) { API_START_INTERVAL } else { API }
}

pub(super) async fn call(method: &str, path: &str, timeout: Duration) -> AgentResult<(u16, Bytes)> {
    call_with(method, path, None, timeout).await
}

pub(super) async fn call_with(
    method: &str,
    path: &str,
    body: Option<&Value>,
    timeout: Duration,
) -> AgentResult<(u16, Bytes)> {
    call_at(std::path::Path::new(SOCKET), method, path, body, timeout).await
}

/// One Engine API call on the Docker socket at `socket` (tests use a fake one).
pub(crate) async fn call_at(
    socket: &std::path::Path,
    method: &str,
    path: &str,
    body: Option<&Value>,
    timeout: Duration,
) -> AgentResult<(u16, Bytes)> {
    call_with_registry_auth(socket, method, path, body, None, timeout).await
}

/// [`call_at`] with Docker's `X-Registry-Auth` header (pulls and pushes from
/// private registries). The value is a credential: never logged.
pub(crate) async fn call_with_registry_auth(
    socket: &std::path::Path,
    method: &str,
    path: &str,
    body: Option<&Value>,
    registry_auth: Option<&str>,
    timeout: Duration,
) -> AgentResult<(u16, Bytes)> {
    let run = async {
        let version = api_for(socket, body).await;
        let stream = tokio::net::UnixStream::connect(socket).await.map_err(|e| unavailable(socket, &e))?;
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
        tokio::spawn(conn);
        let mut req = Request::builder()
            .method(method)
            .uri(format!("http://docker/{version}{path}"))
            .header("Host", "docker")
            .header("Content-Type", "application/json");

        if let Some(auth) = registry_auth {
            req = req.header("X-Registry-Auth", auth);
        }

        let req = req.body(Full::new(body.map_or_else(Bytes::new, |b| Bytes::from(b.to_string()))))?;
        let resp = sender.send_request(req).await?;
        let status = resp.status().as_u16();
        let body = http_body_util::Limited::new(resp.into_body(), MAX_BODY)
            .collect()
            .await
            .map_err(|e| AgentError::failed(format!("reading Docker response: {e}")))?
            .to_bytes();
        Ok((status, body))
    };
    tokio::time::timeout(timeout, run).await.map_err(|_| AgentError::failed("Docker did not respond in time"))?
}

/// Longest single line kept while streaming (a progress line is short).
const MAX_LINE: usize = 1024 * 1024;

/// Runs an Engine API call whose answer is a stream of JSON lines (pulls,
/// pushes, events) without keeping the whole answer: `on_line` sees each
/// line as it arrives. Returns the status. `registry_auth` is a credential
/// and never logged.
pub(crate) async fn call_lines(
    method: &str,
    path: &str,
    registry_auth: Option<&str>,
    timeout: Duration,
    mut on_line: impl FnMut(&str),
) -> AgentResult<u16> {
    let run = async {
        let socket = std::path::Path::new(SOCKET);
        let stream = tokio::net::UnixStream::connect(socket).await.map_err(|e| unavailable(socket, &e))?;
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
        tokio::spawn(conn);
        let mut req = Request::builder()
            .method(method)
            .uri(format!("http://docker/{API}{path}"))
            .header("Host", "docker")
            .header("Content-Type", "application/json");

        if let Some(auth) = registry_auth {
            req = req.header("X-Registry-Auth", auth);
        }

        let req = req.body(Full::new(Bytes::new()))?;
        let resp = sender.send_request(req).await?;
        let status = resp.status().as_u16();
        let mut body = resp.into_body();

        if !(200..300).contains(&status) {
            let raw = http_body_util::Limited::new(body, 64 * 1024)
                .collect()
                .await
                .map(http_body_util::Collected::to_bytes)
                // An unreadable error body still yields the status.
                .unwrap_or_default();
            return Err(docker_error(status, &raw));
        }

        let mut buf: Vec<u8> = Vec::new();

        // Set while dropping the rest of a line that grew too long.
        let mut skipping = false;

        while let Some(frame) = body.frame().await {
            let frame = frame.map_err(|e| AgentError::failed(format!("reading Docker response: {e}")))?;
            let Ok(data) = frame.into_data() else { continue };
            buf.extend_from_slice(&data);

            while let Some(pos) = buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = buf.drain(..=pos).collect();

                if skipping {
                    skipping = false;
                } else {
                    on_line(String::from_utf8_lossy(&line).trim());
                }
            }

            if buf.len() > MAX_LINE {
                // A line this long is not progress: drop it up to its end.
                buf.clear();
                skipping = true;
            }
        }

        if !buf.is_empty() && !skipping {
            on_line(String::from_utf8_lossy(&buf).trim());
        }

        Ok(status)
    };
    tokio::time::timeout(timeout, run).await.map_err(|_| AgentError::failed("Docker did not respond in time"))?
}

/// Opens a streaming Engine API call (`GET`, e.g. logs with `follow=1` or
/// `/events`) on the socket at `socket`: the answer's body arrives as Docker
/// writes it. `Ok(None)` on 404. Waits at most `timeout` for the headers.
pub(crate) async fn stream_at(
    socket: &std::path::Path,
    path: &str,
    timeout: Duration,
) -> AgentResult<Option<hyper::body::Incoming>> {
    let open = async {
        let stream = tokio::net::UnixStream::connect(socket).await.map_err(|e| unavailable(socket, &e))?;
        let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
        tokio::spawn(conn);
        let req = Request::builder()
            .method("GET")
            .uri(format!("http://docker/{API}{path}"))
            .header("Host", "docker")
            .body(Full::new(Bytes::new()))?;
        sender.send_request(req).await.map_err(AgentError::from)
    };
    let resp = tokio::time::timeout(timeout, open)
        .await
        .map_err(|_| AgentError::failed("Docker did not respond in time"))??;
    let status = resp.status().as_u16();
    if status == 404 {
        return Ok(None);
    }

    if status != 200 {
        let body = http_body_util::Limited::new(resp.into_body(), 64 * 1024)
            .collect()
            .await
            .map(http_body_util::Collected::to_bytes)
            .unwrap_or_default();
        return Err(docker_error(status, &body));
    }

    Ok(Some(resp.into_body()))
}

/// The error for a Docker socket that does not answer.
pub(super) fn unavailable(socket: &std::path::Path, e: &std::io::Error) -> AgentError {
    AgentError::unsupported(format!("{} ({}: {e})", forge_catalog::apps::DOCKER_UNAVAILABLE, socket.display()))
}
