//! Running one health-check exec in a Forge app's container, bounded and cleaned up on drop.

use std::time::Duration;

use http_body_util::{BodyExt, Full};
use hyper::Request;
use hyper::body::Bytes;
use hyper_util::rt::TokioIo;
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};

use super::{
    EXEC_QUICK, EXEC_TAIL, ExecEnd, ExecTarget, SOCKET, StuckRuns, api, call_with, docker_error, end_exec,
    exec_create_body, is_app_container, unavailable,
};

/// Ends a started exec when the run is dropped before it finished: the
/// check's timeout fired, or the agent disconnected and the helper dropped
/// the request. Ending needs calls to Docker, so it happens in a task of
/// its own; a run that cannot be ended is remembered as stuck.
pub(super) struct ExecGuard {
    pub(super) exec: String,
    pub(super) container: String,
    pub(super) check: String,
    pub(super) stuck: std::sync::Arc<StuckRuns>,
    pub(super) armed: bool,
}

impl ExecGuard {
    /// The run ended by itself: nothing to end.
    pub(super) fn disarm(mut self) {
        self.armed = false;
    }
}

impl Drop for ExecGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }

        // Until it is known to be gone, the check is not started again.
        self.stuck.remember(&self.check, &self.exec, &self.container);
        let (exec, container, check, stuck) =
            (self.exec.clone(), self.container.clone(), self.check.clone(), self.stuck.clone());

        if let Ok(rt) = tokio::runtime::Handle::try_current() {
            rt.spawn(async move {
                if end_exec(&exec, &container).await {
                    stuck.forget(&check);
                }
            });
        }
    }
}

/// Docker's stdout/stderr stream of a run without a TTY, demultiplexed as
/// it arrives: only the end of the payload is kept, however much there is.
#[derive(Debug, Default)]
pub(super) struct StreamTail {
    header: Vec<u8>,
    /// Payload bytes of the current frame still to come.
    remaining: usize,
    pub(super) tail: Vec<u8>,
}

impl StreamTail {
    pub(super) fn feed(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            if self.remaining == 0 {
                let need = 8 - self.header.len();
                let (head, rest) = data.split_at(need.min(data.len()));
                self.header.extend_from_slice(head);
                data = rest;

                if let [_, _, _, _, a, b, c, d] = self.header[..] {
                    self.remaining = u32::from_be_bytes([a, b, c, d]) as usize;
                    self.header.clear();
                }

                continue;
            }

            let (payload, rest) = data.split_at(self.remaining.min(data.len()));
            self.remaining -= payload.len();
            self.tail.extend_from_slice(payload);
            let cut = self.tail.len().saturating_sub(EXEC_TAIL);
            self.tail.drain(..cut);
            data = rest;
        }
    }
}

/// Starts the exec and reads its output stream to the end, keeping the end
/// of the output. `Ok(Err(detail))`: Docker refused to start it.
async fn exec_start(exec: &str) -> AgentResult<Result<Vec<u8>, String>> {
    let stream =
        tokio::net::UnixStream::connect(SOCKET).await.map_err(|e| unavailable(std::path::Path::new(SOCKET), &e))?;
    let (mut sender, conn) = hyper::client::conn::http1::handshake(TokioIo::new(stream)).await?;
    tokio::spawn(conn);
    let req = Request::builder()
        .method("POST")
        .uri(format!("http://docker/v1.43/exec/{exec}/start"))
        .header("Host", "docker")
        .header("Content-Type", "application/json")
        .body(Full::new(Bytes::from(json!({ "Detach": false, "Tty": false }).to_string())))?;
    let resp = sender.send_request(req).await?;
    let status = resp.status().as_u16();
    let mut body = resp.into_body();
    let mut tail = StreamTail::default();

    // An error answer is JSON, not a stream: its first bytes are kept as they are.
    let mut error = Vec::new();

    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|e| AgentError::failed(format!("reading Docker response: {e}")))?;
        if let Some(data) = frame.data_ref() {
            if status == 200 {
                tail.feed(data);
            } else {
                let room = 4096usize.saturating_sub(error.len());

                // `get` cannot miss: the range ends at or before the data's end.
                error.extend_from_slice(data.get(..room.min(data.len())).unwrap_or_default());
            }
        }
    }

    Ok(if status == 200 { Ok(tail.tail) } else { Err(docker_error(status, &error).to_string()) })
}

/// Runs `cmd` in the Forge app container of `target` for a health check
/// (D-111) and waits at most `limit`. `Err` only when Docker itself cannot
/// be asked.
pub async fn exec_in_app(
    target: &ExecTarget,
    cmd: &[String],
    limit: Duration,
    stuck: &std::sync::Arc<StuckRuns>,
) -> AgentResult<ExecEnd> {
    let name = target.container.as_str();
    if !crate::helper::valid_app_container(name) {
        return Err(AgentError::invalid(format!("`{name}` is not a Forge app container")));
    }

    if let Some((exec, container)) = stuck.get(&target.check) {
        if !end_exec(&exec, &container).await {
            return Ok(ExecEnd::StillRunning);
        }

        stuck.forget(&target.check);
    }

    let Some(c) = api("GET", &format!("/containers/{name}/json"), None, EXEC_QUICK).await? else {
        return Ok(ExecEnd::NotRunning);
    };

    if !is_app_container(&c, &target.app_label) {
        return Ok(ExecEnd::Foreign);
    }

    if c.pointer("/State/Running").and_then(Value::as_bool) != Some(true) {
        return Ok(ExecEnd::NotRunning);
    }

    // An empty id matches no cgroup, so nothing is ever signalled for it.
    let container = c["Id"].as_str().unwrap_or_default().to_owned();

    // By id from here on: the name could be given to another container.
    let by_id = if container.is_empty() { name } else { container.as_str() };
    let (status, bytes) =
        call_with("POST", &format!("/containers/{by_id}/exec"), Some(&exec_create_body(cmd)), EXEC_QUICK).await?;

    let exec = match status {
        201 => serde_json::from_slice::<Value>(&bytes).ok().and_then(|v| v["Id"].as_str().map(str::to_owned)),
        // Gone, stopped or paused since the inspect.
        404 | 409 => return Ok(ExecEnd::NotRunning),
        _ => return Err(docker_error(status, &bytes)),
    };

    let Some(exec) = exec.filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_hexdigit())) else {
        return Err(AgentError::failed("Docker returned no exec id"));
    };

    // From here until the exit code is read, dropping this future (timeout
    // below, or the agent going away) ends the process in the container.
    let guard = ExecGuard {
        exec: exec.clone(),
        container: container.clone(),
        check: target.check.clone(),
        stuck: stuck.clone(),
        armed: true,
    };

    let output = match tokio::time::timeout(limit, exec_start(&exec)).await {
        Ok(Ok(Ok(output))) => output,
        Ok(Ok(Err(detail))) => {
            guard.disarm();
            return Ok(ExecEnd::StartFailed { detail });
        }
        Ok(Err(e)) => return Err(e),
        // Closing the stream does not end the process: the guard does.
        Err(_) => return Ok(ExecEnd::TimedOut),
    };

    // The stream ends just before Docker records the exit code.
    for _ in 0..20 {
        // 404: Docker forgot the exec; there is no exit code to read.
        let v = api("GET", &format!("/exec/{exec}/json"), None, EXEC_QUICK).await?.unwrap_or(Value::Null);
        if v["Running"].as_bool() != Some(true)
            && let Some(code) = v["ExitCode"].as_i64()
        {
            guard.disarm();
            return Ok(ExecEnd::Exited { code: i32::try_from(code).unwrap_or(-1), output });
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
    }

    Err(AgentError::failed("Docker did not report how the command ended"))
}
