//! Waiting for people to decide. The request outlives the connection: the
//! same command sent again finds it.

use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use forge_core::remote_requests::{RemoteRequest, RequestStatus};
use forge_core::{RemoteRequestId, Timestamp};
use serde::Serialize;

use super::super::{Control, RECHECK, send_status};
use super::hold::Pong;
use super::{Gate, Stop};
use crate::api::audit_value::audit_value;
use crate::error_codes;

/// How often a request is looked at.
const LOOK: Duration = Duration::from_secs(1);
/// How often the client hears that it still waits, so that nothing on the
/// way closes a silent connection.
const SAY: Duration = Duration::from_secs(20);

/// Somebody else has to decide.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename = "waiting")]
struct Waiting {
    request: RemoteRequestId,
    /// When it ends without an answer.
    expires_at: Timestamp,
    /// How many approved, and how many must.
    approved: usize,
    needed: u8,
}

impl Gate<'_> {
    async fn say(&self, socket: &mut WebSocket, r: &RemoteRequest) -> Result<(), Stop> {
        let decided = self.check.state.approvals.repository().remote_decisions(&[r.id]).await?;
        let frame = Waiting {
            request: r.id,
            expires_at: r.expires_at,
            approved: decided.iter().filter(|d| d.approve).count(),
            needed: r.needs.iter().map(|n| n.approvers).max().unwrap_or(1),
        };

        if send_status(socket, audit_value(&frame)).await { Ok(()) } else { Err(Stop::Gone) }
    }

    /// Returns once the request is approved.
    pub(super) async fn wait(&self, socket: &mut WebSocket, r: &RemoteRequest, stay: bool) -> Result<(), Stop> {
        self.say(socket, r).await?;

        if !stay {
            return Err(Stop::new(
                error_codes::APPROVAL_PENDING,
                format!("request {} waits for an approval. Once it is approved, send the same again", r.id),
            ));
        }

        let approvals = &self.check.state.approvals;
        let mut look = tokio::time::interval(LOOK);

        // The first tick of an interval comes at once.
        let mut check = tokio::time::interval(RECHECK);
        let mut say = tokio::time::interval(SAY);
        check.tick().await;
        say.tick().await;

        loop {
            tokio::select! {
                _ = look.tick() => {}
                _ = check.tick() => {
                    if !self.check.holds().await {
                        return Err(Stop::new(error_codes::FORBIDDEN, "your access ended while this waited"));
                    }
                }
                _ = say.tick() => self.say(socket, r).await?,
                msg = socket.recv() => match msg {
                    Some(Ok(Message::Text(t))) => {
                        if let Ok(Control::Ping { t }) = serde_json::from_str(&t) {
                            let _ = send_status(socket, audit_value(&Pong { t })).await;
                        }

                        continue;
                    }
                    Some(Ok(Message::Close(_)) | Err(_)) | None => return Err(Stop::Gone),
                    Some(Ok(_)) => continue,
                },
            }

            let now = approvals.get(r.id).await?;

            match now.status_at(self.check.state.clock.now()) {
                RequestStatus::Approved => return Ok(()),
                RequestStatus::Pending => {}
                RequestStatus::Denied => return Err(self.denied(&now).await?),
                RequestStatus::Expired => {
                    return Err(Stop::new(error_codes::APPROVAL_EXPIRED, "nobody answered in time; ask again"));
                }
                RequestStatus::Cancelled => {
                    return Err(Stop::new(error_codes::APPROVAL_CANCELLED, "the request was taken back"));
                }
                RequestStatus::Used => {
                    return Err(Stop::new(error_codes::APPROVAL_USED, "this approval was used already"));
                }
            }
        }
    }

    /// The refusal for a request somebody denied, with their note.
    async fn denied(&self, r: &RemoteRequest) -> Result<Stop, Stop> {
        let decided = self.check.state.approvals.repository().remote_decisions(&[r.id]).await?;
        let note = decided.into_iter().find(|d| !d.approve).and_then(|d| d.note);
        let message = note.map_or_else(|| "denied".to_owned(), |n| format!("denied: {n}"));

        Ok(Stop::new(error_codes::APPROVAL_DENIED, message))
    }
}
