//! The recording of what a shell shows (D-337).

use std::pin::Pin;
use std::task::{Context, Poll};

use axum::extract::ws::{Message, WebSocket};
use forge_command_log::recordings::{NewRecording, Recordings, Tape};
use forge_core::remote::TermSize;
use forge_core::remote_requests::{RemoteAlarm, RemoteEvent};
use forge_core::terminal_recordings::{MOST_OUTPUT, MOST_RECORDED, RecordingCut};
use forge_core::{EntityRef, ServerId, WorkspaceId, audit_actions};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

use super::gate::Stop;
use crate::api::areas::RemoteState;
use crate::auth::Caller;
use crate::error_codes;

/// Shown first in a shell that is recorded, whatever the client.
const BANNER: &str = "This session is recorded.\r\n";
/// Why a shell ended, or did not start, that has to be recorded.
pub(crate) const NOT_RECORDED: &str = "not_recorded";

/// What may be recorded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Keep {
    /// A shell, or a command with a terminal, which may be a shell.
    Shell,
    /// The output of one command, because a rule says so.
    Output,
    /// The output of a command that nobody asked to keep.
    Nothing,
}

/// The session to record.
#[derive(Debug)]
pub(crate) struct ToTape<'a> {
    pub(crate) session: &'a str,
    pub(crate) workspace: WorkspaceId,
    pub(crate) server_id: ServerId,
    pub(crate) size: TermSize,
    pub(crate) keep: Keep,
}

/// The recording of one session, if it has one.
#[derive(Debug)]
pub(crate) struct Taped {
    tape: Option<Tape>,
    /// Whether the session ends when its recording does.
    required: bool,
    shell: bool,
    recordings: Recordings,
    alarm: RemoteAlarm,
}

impl Taped {
    /// Starts a recording where one is wanted.
    pub(crate) async fn start(state: &RemoteState, caller: &Caller, to: ToTape<'_>) -> Result<Self, Stop> {
        let recordings = state.command_log.recordings.clone();
        let policy = recordings.policy().await?;
        let (_, protected) = state.rules.environments_of(to.workspace, to.server_id).await?;

        let wanted = match to.keep {
            Keep::Shell => Recordings::wanted(policy, protected),
            Keep::Output => true,
            Keep::Nothing => false,
        };

        let user = &caller.session.user;
        let person = user.username.clone().or_else(|| user.email.clone()).unwrap_or_else(|| user.id.to_string());
        let mut taped = Self {
            tape: None,
            required: policy.required,
            shell: to.keep == Keep::Shell,
            recordings,
            alarm: RemoteAlarm {
                event: RemoteEvent::Unrecorded,
                key: to.session.to_owned(),
                workspace_id: to.workspace,
                server_id: Some(to.server_id),
                user_id: user.id,
                text: format!("{person} has a session that is not recorded"),
            },
        };

        if !wanted {
            return Ok(taped);
        }

        let new = NewRecording {
            session: to.session.to_owned(),
            workspace_id: to.workspace,
            server_id: to.server_id,
            size: to.size,
            most: if to.keep == Keep::Shell { MOST_RECORDED } else { MOST_OUTPUT },
        };

        match taped.recordings.start(new).await {
            Ok(tape) => taped.tape = Some(tape),
            Err(e) => {
                tracing::error!(error = %e, session = to.session, "a recording did not start");

                if policy.required {
                    let message = "this session has to be recorded, and the recording did not start";
                    let node = EntityRef::server(to.server_id);
                    let action = audit_actions::TERMINAL_UNRECORDED;
                    caller.audit_denied(action, &node, Some(to.workspace), message).await;

                    return Err(Stop::new(error_codes::NOT_RECORDED, message));
                }

                taped.missed();
            }
        }

        Ok(taped)
    }

    pub(crate) const fn active(&self) -> bool {
        self.tape.is_some()
    }

    /// Says in the shell itself that it is recorded, so that every client
    /// shows it. `tag`: the first byte of a command's frames. `false`: the
    /// client is gone.
    pub(crate) async fn tell(&self, socket: &mut WebSocket, tag: Option<u8>) -> bool {
        if !self.active() {
            return true;
        }

        let text: Vec<u8> = tag.into_iter().chain(BANNER.bytes()).collect();

        socket.send(Message::Binary(text.into())).await.is_ok()
    }

    /// Records output. `false`: the session has to end, because it is no
    /// longer recorded.
    pub(crate) fn output(&mut self, data: &[u8]) -> bool {
        let Some(why) = self.tape.as_mut().and_then(|t| t.output(data)) else { return true };

        self.tape = None;

        // The output of a command is only kept up to its limit.
        if why == RecordingCut::TooLarge && !self.shell {
            return true;
        }

        self.missed();

        !self.required
    }

    pub(crate) fn resized(&mut self, size: TermSize) {
        if let Some(t) = &mut self.tape {
            t.resized(size);
        }
    }

    /// Tells people, without holding up the session.
    fn missed(&self) {
        let (recordings, alarm) = (self.recordings.clone(), self.alarm.clone());

        tokio::spawn(async move { recordings.missed(&alarm).await });
    }
}

/// A stream whose output is recorded while it is read.
#[derive(Debug)]
pub(crate) struct TapedStream<S> {
    pub(crate) inner: S,
    pub(crate) taped: Option<Taped>,
}

impl<S: AsyncRead + Unpin> AsyncRead for TapedStream<S> {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buf: &mut ReadBuf<'_>) -> Poll<std::io::Result<()>> {
        let before = buf.filled().len();
        std::task::ready!(Pin::new(&mut self.inner).poll_read(cx, buf))?;

        let kept = self.taped.as_mut().is_none_or(|t| t.output(&buf.filled()[before..]));

        Poll::Ready(if kept { Ok(()) } else { Err(std::io::Error::other(NOT_RECORDED)) })
    }
}

impl<S: AsyncWrite + Unpin> AsyncWrite for TapedStream<S> {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, data: &[u8]) -> Poll<std::io::Result<usize>> {
        Pin::new(&mut self.inner).poll_write(cx, data)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}
