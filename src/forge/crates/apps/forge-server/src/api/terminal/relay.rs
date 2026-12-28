//! Relaying frames between the WebSocket and a shell or exec.

use axum::extract::ws::{Message, WebSocket};
use forge_core::remote::{ExecEvent, ExecReader, ShellReader, ShellWriter, TermSize};
use serde_json::json;

use super::*;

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
    revoked: &mut tokio::sync::watch::Receiver<bool>,
) -> (u64, u64, &'static str) {
    let (mut bytes_in, mut bytes_out) = (0u64, 0u64);
    let deadline = tokio::time::Instant::now() + MAX_LIFETIME;
    let mut recheck = tokio::time::interval(RECHECK);
    recheck.tick().await;

    let reason = loop {
        tokio::select! {
            () = tokio::time::sleep_until(deadline) => break "max_lifetime",
            _ = revoked.changed() => break "revoked",
            _ = recheck.tick() => {
                if !session.still_allowed().await {
                    break "session_ended";
                }
            }
            out = reader.recv() => match out {
                Some(data) => {
                    bytes_out += data.len() as u64;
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

    (bytes_in, bytes_out, reason)
}

/// Relays one exec session: stdin in, tagged stdout/stderr out, then the
/// exit status. Returns `(exit status, bytes in, bytes out, reason)`.
pub(crate) async fn relay_exec(
    socket: &mut WebSocket,
    mut reader: Box<dyn ExecReader>,
    writer: Box<dyn ShellWriter>,
    session: &Recheck<'_>,
    revoked: &mut tokio::sync::watch::Receiver<bool>,
) -> (Option<u32>, u64, u64, &'static str) {
    let (mut bytes_in, mut bytes_out, mut status) = (0u64, 0u64, None);
    let deadline = tokio::time::Instant::now() + MAX_LIFETIME;
    let mut recheck = tokio::time::interval(RECHECK);
    recheck.tick().await;
    let mut input_open = true;

    let reason = loop {
        tokio::select! {
            () = tokio::time::sleep_until(deadline) => break "max_lifetime",
            _ = revoked.changed() => break "revoked",
            _ = recheck.tick() => {
                if !session.still_allowed().await {
                    break "session_ended";
                }
            }
            ev = reader.recv() => match ev {
                Some(ExecEvent::Stdout(d) | ExecEvent::Stderr(d)) if d.is_empty() => {}
                Some(ExecEvent::Stdout(d)) => {
                    bytes_out += d.len() as u64;
                    let mut f = Vec::with_capacity(d.len() + 1);
                    f.push(1u8);
                    f.extend_from_slice(&d);
                    if socket.send(Message::Binary(f.into())).await.is_err() {
                        break "client_gone";
                    }
                }
                Some(ExecEvent::Stderr(d)) => {
                    bytes_out += d.len() as u64;
                    let mut f = Vec::with_capacity(d.len() + 1);
                    f.push(2u8);
                    f.extend_from_slice(&d);
                    if socket.send(Message::Binary(f.into())).await.is_err() {
                        break "client_gone";
                    }
                }
                Some(ExecEvent::Exit(code)) => {
                    status = Some(code);
                    let _ = send_status(socket, json!({"type": "exit", "code": code})).await;
                }
                None => break "exited",
            },
            msg = socket.recv(), if input_open => match msg {
                Some(Ok(Message::Binary(data))) => {
                    bytes_in += data.len() as u64;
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

    (status, bytes_in, bytes_out, reason)
}
