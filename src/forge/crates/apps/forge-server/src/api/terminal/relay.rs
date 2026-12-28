//! Relaying frames between the WebSocket and a shell or exec.

use axum::extract::ws::{Message, WebSocket};
use forge_command_log::HASHED_INPUT;
use forge_core::Timestamp;
use forge_core::command_log::Outcome;
use forge_core::remote::{ExecEvent, ExecReader, ShellReader, ShellWriter, TermSize};
use forge_secrets::crypto::Sha256Stream;
use serde_json::json;

use super::*;
use crate::api::audit_value::audit_value;

/// The first byte of a frame with a command's standard error.
pub(crate) const STDERR: u8 = 2;

/// Keeps the SSH connection alive for as long as its shell is read.
pub(crate) struct Holder {
    pub(crate) inner: Box<dyn ShellReader>,
    pub(crate) _session: Box<dyn forge_core::remote::RemoteSession>,
}

#[async_trait::async_trait]
impl ShellReader for Holder {
    async fn recv(&mut self) -> Option<Vec<u8>> {
        self.inner.recv().await
    }
}

pub(crate) async fn relay(
    socket: &mut WebSocket,
    mut reader: Box<dyn ShellReader>,
    writer: Box<dyn ShellWriter>,
    session: &Recheck<'_>,
    until: Option<Timestamp>,
    revoked: &mut tokio::sync::watch::Receiver<bool>,
    taped: &mut Taped,
) -> Outcome {
    let (mut bytes_in, mut bytes_out) = (0u64, 0u64);
    let deadline = tokio::time::Instant::now() + MAX_LIFETIME;
    let mut watch = Watch::new(session, AtClose::End, until);

    let reason = loop {
        tokio::select! {
            () = tokio::time::sleep_until(deadline) => break "max_lifetime",
            _ = revoked.changed() => break "revoked",
            () = watch.due() => match watch.look().await {
                Step::Go => {}
                Step::Tell(notice) => {
                    let _ = send_status(socket, audit_value(&notice)).await;
                }
                Step::End(reason) => break reason,
            },
            out = reader.recv() => match out {
                Some(data) => {
                    bytes_out += data.len() as u64;

                    if !taped.output(&data) {
                        break NOT_RECORDED;
                    }

                    if socket.send(Message::Binary(data.into())).await.is_err() {
                        break "client_gone";
                    }
                }
                None => break "shell_exited",
            },
            msg = tokio::time::timeout(IDLE_TIMEOUT, socket.recv()) => match msg {
                Err(_) => break "idle_timeout",
                Ok(Some(Ok(Message::Binary(data)))) => {
                    bytes_in += data.len() as u64;
                    if writer.write(&data).await.is_err() {
                        break "write_failed";
                    }
                }
                Ok(Some(Ok(Message::Text(t)))) => match serde_json::from_str::<Control>(&t) {
                    Ok(Control::Resize { cols, rows }) => {
                        taped.resized(TermSize { cols, rows });
                        let _ = writer.resize(TermSize { cols, rows }).await;
                    }
                    Ok(Control::Ping { t }) => {
                        let _ = send_status(socket, json!({"type": "pong", "t": t})).await;
                    }
                    _ => {}
                },
                Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) => break "client_closed",
                Ok(Some(Ok(_))) => {}
            },
        }
    };

    writer.close().await;

    Outcome { reason: reason.into(), bytes_in, bytes_out, ..Outcome::default() }
}

/// Sends input that came before the start, then its end.
async fn feed(writer: &dyn ShellWriter, input: &[u8]) -> forge_core::DomainResult<()> {
    for piece in input.chunks(32 * 1024) {
        writer.write(piece).await?;
    }

    writer.eof().await
}

/// Relays one exec session: stdin in, tagged stdout/stderr out, then the
/// exit status. `early` is the whole input of a command that was approved
/// with it; the client then sends no more.
pub(crate) async fn relay_exec(
    socket: &mut WebSocket,
    mut reader: Box<dyn ExecReader>,
    writer: Box<dyn ShellWriter>,
    session: &Recheck<'_>,
    early: Option<Vec<u8>>,
    revoked: &mut tokio::sync::watch::Receiver<bool>,
    taped: &mut Taped,
) -> Outcome {
    let (mut bytes_in, mut bytes_out, mut exit_status) = (0u64, 0u64, None);
    let mut input = Sha256Stream::default();
    let early = early.inspect(|data| {
        bytes_in = data.len() as u64;
        input.update(data);
    });

    // Next to the output, which a command may not wait with.
    let mut feeding = early.is_some();
    let feed = feed(writer.as_ref(), early.as_deref().unwrap_or(&[]));
    tokio::pin!(feed);
    let deadline = tokio::time::Instant::now() + MAX_LIFETIME;
    let mut watch = Watch::new(session, AtClose::Finish, None);
    let mut input_open = !feeding;

    let reason = loop {
        tokio::select! {
            () = tokio::time::sleep_until(deadline) => break "max_lifetime",
            _ = revoked.changed() => break "revoked",
            () = watch.due() => match watch.look().await {
                Step::Go => {}
                Step::Tell(notice) => {
                    let _ = send_status(socket, audit_value(&notice)).await;
                }
                Step::End(reason) => break reason,
            },
            fed = &mut feed, if feeding => {
                feeding = false;

                if fed.is_err() {
                    break "write_failed";
                }
            }
            ev = reader.recv() => match ev {
                Some(ExecEvent::Stdout(d) | ExecEvent::Stderr(d)) if d.is_empty() => {}
                Some(ExecEvent::Stdout(d)) => {
                    bytes_out += d.len() as u64;

                    if !taped.output(&d) {
                        break NOT_RECORDED;
                    }

                    let mut f = Vec::with_capacity(d.len() + 1);
                    f.push(1u8);
                    f.extend_from_slice(&d);
                    if socket.send(Message::Binary(f.into())).await.is_err() {
                        break "client_gone";
                    }
                }
                Some(ExecEvent::Stderr(d)) => {
                    bytes_out += d.len() as u64;

                    if !taped.output(&d) {
                        break NOT_RECORDED;
                    }

                    let mut f = Vec::with_capacity(d.len() + 1);
                    f.push(STDERR);
                    f.extend_from_slice(&d);
                    if socket.send(Message::Binary(f.into())).await.is_err() {
                        break "client_gone";
                    }
                }
                Some(ExecEvent::Exit(code)) => {
                    exit_status = Some(code);
                    let _ = send_status(socket, json!({"type": "exit", "code": code})).await;
                }
                None => break "exited",
            },
            msg = socket.recv(), if input_open => match msg {
                Some(Ok(Message::Binary(data))) => {
                    bytes_in += data.len() as u64;
                    input.update(&data);
                    if writer.write(&data).await.is_err() {
                        break "write_failed";
                    }
                }
                Some(Ok(Message::Text(t))) => match serde_json::from_str::<Control>(&t) {
                    Ok(Control::Eof) => {
                        input_open = false;
                        let _ = writer.eof().await;
                    }
                    Ok(Control::Resize { cols, rows }) => {
                        taped.resized(TermSize { cols, rows });
                        let _ = writer.resize(TermSize { cols, rows }).await;
                    }
                    Ok(Control::Ping { t }) => {
                        let _ = send_status(socket, json!({"type": "pong", "t": t})).await;
                    }
                    _ => {}
                },
                Some(Ok(Message::Close(_)) | Err(_)) | None => break "client_closed",
                Some(Ok(_)) => {}
            },
        }
    };

    writer.close().await;

    let stdin_sha256 = (bytes_in >= HASHED_INPUT).then(|| input.finish_hex());

    Outcome { reason: reason.into(), exit_status, bytes_in, bytes_out, stdin_sha256 }
}
