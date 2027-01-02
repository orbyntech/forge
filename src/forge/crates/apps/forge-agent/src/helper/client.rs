//! The agent's side: sending a request to the helper and reading its answer.

#[cfg(unix)]
use crate::error::AgentError;

#[cfg(unix)]
use super::SOCKET;
use super::{HelperRequest, HelperResponse};

/// Sends a command's privileged request as the signed command itself, so a
/// helper that pinned Forge's key verifies it and derives the request on its
/// own. Only a helper older than this protocol, which cannot know signed
/// requests and so has no pin either, gets the plain request instead.
pub async fn call_signed(
    req: &HelperRequest,
    signed: &forge_proto::messages::SignedCommand,
    timeout: std::time::Duration,
) -> HelperResponse {
    if cfg!(not(unix)) {
        // Windows: requests run in the agent's own process (LocalSystem).
        return call(req, timeout).await;
    }

    let envelope =
        HelperRequest::Signed { command: forge_secrets::crypto::b64url(&prost::Message::encode_to_vec(signed)) };
    let r = call(&envelope, timeout).await;
    if !r.ok && r.error.as_deref().is_some_and(is_old_helper) {
        return call(req, timeout).await;
    }

    r
}

/// The answer of a helper that predates signed requests.
fn is_old_helper(error: &str) -> bool {
    error.contains("unknown variant `signed`")
}

/// Waits until the helper listens, at most `within`.
#[cfg(unix)]
pub async fn wait_until_up(within: std::time::Duration) {
    let up = async {
        while tokio::net::UnixStream::connect(SOCKET).await.is_err() {
            tokio::time::sleep(std::time::Duration::from_millis(250)).await;
        }
    };

    if tokio::time::timeout(within, up).await.is_err() {
        tracing::warn!("the helper is not running; what only it knows is missing from the node's facts");
    }
}

/// Windows has no helper to wait for.
#[cfg(not(unix))]
pub async fn wait_until_up(_: std::time::Duration) {}

/// Sends one request to the helper service and waits for its answer.
#[cfg(unix)]
pub async fn call(req: &HelperRequest, timeout: std::time::Duration) -> HelperResponse {
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let run = async {
        let mut stream = tokio::net::UnixStream::connect(SOCKET).await.map_err(|e| {
            AgentError::unsupported(format!(
                "forge-agent-helper is not running ({SOCKET}: {e}); re-run the node installer"
            ))
        })?;
        let mut line = serde_json::to_string(req).map_err(AgentError::from)?;
        line.push('\n');
        stream.write_all(line.as_bytes()).await.map_err(AgentError::from)?;
        let mut reader = BufReader::new(stream);

        // Zero or more `{"progress": "<line>"}` lines, then the response.
        loop {
            let mut resp = String::new();
            if reader.read_line(&mut resp).await.map_err(AgentError::from)? == 0 {
                return Err(AgentError::failed("helper closed the connection"));
            }

            if let Ok(p) = serde_json::from_str::<Progress>(&resp) {
                crate::progress::push(&p.progress);
                continue;
            }

            return serde_json::from_str::<HelperResponse>(&resp)
                .map_err(|e| AgentError::invalid(format!("bad helper response: {e}")));
        }
    };

    match tokio::time::timeout(timeout, run).await {
        Ok(Ok(r)) => r,
        Ok(Err(e)) => HelperResponse::failed(e),
        Err(_) => HelperResponse::failed("helper timed out"),
    }
}

/// A line of live output sent by the helper before its response.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Progress {
    pub progress: String,
}

/// Windows: the agent service runs as LocalSystem, so package requests run
/// in-process (validated against the catalog again first). Other requests
/// have no Windows implementation yet.
#[cfg(not(unix))]
pub async fn call(req: &HelperRequest, timeout: std::time::Duration) -> HelperResponse {
    match req {
        HelperRequest::Package { package, version, action, params } => {
            match forge_catalog::validate(package, version, action, params) {
                Ok(v) => {
                    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
                    let forward = tokio::spawn(async move {
                        while let Some(l) = rx.recv().await {
                            crate::progress::push(&l);
                        }
                    });
                    let r = tokio::time::timeout(timeout, crate::apps::recipes::run(&v, Some(&tx))).await;
                    drop(tx);
                    let _ = forward.await;
                    r.unwrap_or_else(|_| HelperResponse::failed("package action timed out"))
                }
                Err(e) => HelperResponse::failed(format!("rejected: {e}")),
            }
        }
        HelperRequest::Files { files } => {
            match tokio::time::timeout(timeout, crate::files::run_async(files.clone())).await {
                Ok(Ok(d)) => {
                    HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: Some(d) }
                }
                Ok(Err(e)) => HelperResponse::failed(e),
                Err(_) => HelperResponse::failed("file operation timed out"),
            }
        }
        HelperRequest::Process { process } => {
            let op = process.clone();
            let run = tokio::task::spawn_blocking(move || crate::telemetry::processes::run(&op));
            match tokio::time::timeout(timeout, run).await {
                Ok(Ok(Ok(d))) => {
                    HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: Some(d) }
                }
                Ok(Ok(Err(e))) => HelperResponse::failed(e),
                Ok(Err(e)) => HelperResponse::failed(e.to_string()),
                Err(_) => HelperResponse::failed("process action timed out"),
            }
        }
        // DNS records feed forge-dns, which runs on Linux nodes only, so
        // Windows writes the hosts file and ignores them.
        HelperRequest::Names { suffix, entries, containers, .. } => {
            match tokio::time::timeout(
                timeout,
                crate::fabric::host_names::apply(suffix.clone(), entries.clone(), *containers),
            )
            .await
            {
                Ok(Ok(d)) => {
                    HelperResponse { ok: true, state: None, error: None, output: None, details: None, data: Some(d) }
                }
                Ok(Err(e)) => HelperResponse::failed(e),
                Err(_) => HelperResponse::failed("writing the hosts file timed out"),
            }
        }
        _ => HelperResponse::failed("this action is not supported on Windows yet"),
    }
}
