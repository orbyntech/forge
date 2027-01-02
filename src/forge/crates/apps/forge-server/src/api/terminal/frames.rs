//! The status frames of a session, and how its connection ends.

use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use serde::Serialize;

use crate::api::audit_value::audit_value;
use crate::error::ApiError;

pub(crate) async fn send_status(socket: &mut WebSocket, v: serde_json::Value) -> bool {
    socket.send(Message::Text(v.to_string().into())).await.is_ok()
}

/// How long a client has to answer the close.
const HANG_UP: Duration = Duration::from_secs(3);

/// Closes the connection once the client has everything. Closing at once,
/// with something of the client's unread, would reset it and lose the last
/// frames: the exit status and why it ended.
pub(crate) async fn hang_up(mut socket: WebSocket) {
    if socket.send(Message::Close(None)).await.is_err() {
        return;
    }

    let answered = async { while let Some(Ok(_)) = socket.recv().await {} };
    let _ = tokio::time::timeout(HANG_UP, answered).await;
}

/// The last frames of a session that never started.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Ending<'a> {
    /// `code` is stable, such as `approval_denied`.
    Error {
        message: &'a str,
        code: &'a str,
    },
    Closed {
        reason: &'static str,
    },
}

/// Ends a session that never started.
pub(crate) async fn end_unstarted(socket: &mut WebSocket, e: &ApiError, reason: &'static str) {
    for frame in [Ending::Error { message: &e.message, code: e.code }, Ending::Closed { reason }] {
        let _ = send_status(socket, audit_value(&frame)).await;
    }
}

/// The reason of a session that nothing would show had started.
pub(crate) const NOT_AUDITED: &str = "not_audited";

/// Ends a session that never started, because nothing would show it did.
pub(crate) async fn refuse_unaudited(socket: &mut WebSocket, e: &ApiError) {
    end_unstarted(socket, e, NOT_AUDITED).await;
}
