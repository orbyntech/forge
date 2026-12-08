//! One SSH connection: password login as a grant and the `sftp` subsystem only.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;

use forge_core::model::AuditOutcome;
use forge_files::Actor;
use russh::server::{Auth, Msg, Session};
use russh::{Channel, ChannelId};
use serde_json::json;

use crate::server::Shared;
use crate::sftp;

pub(crate) struct SshSession {
    pub(crate) id: u64,
    pub(crate) peer: SocketAddr,
    pub(crate) shared: Arc<Shared>,
    pub(crate) actor: Option<Actor>,
    pub(crate) channels: HashMap<ChannelId, Channel<Msg>>,
    /// Session channels counted against the grant's limit.
    pub(crate) counted: std::collections::HashSet<ChannelId>,
}

impl SshSession {
    /// Frees a session channel's slot (once, however it closed).
    fn release(&mut self, channel: ChannelId) {
        self.channels.remove(&channel);

        if self.counted.remove(&channel) {
            self.shared.sessions.close_channel(self.id);
        }
    }
}

impl Drop for SshSession {
    fn drop(&mut self) {
        self.shared.sessions.remove(self.id);

        if let Some(actor) = self.actor.take() {
            let files = self.shared.files.clone();
            let peer = self.peer.ip().to_string();
            tokio::spawn(async move {
                files
                    .grant_event(
                        &actor,
                        forge_core::audit_actions::FILE_SFTP_DISCONNECT,
                        AuditOutcome::Success,
                        json!({ "peer": peer }),
                    )
                    .await;
            });
        }
    }
}

impl russh::server::Handler for SshSession {
    type Error = russh::Error;

    async fn auth_password(&mut self, user: &str, password: &str) -> Result<Auth, Self::Error> {
        let ip = self.peer.ip();
        if self.shared.throttle.blocked(ip) {
            return Ok(Auth::reject());
        }

        match self.shared.files.authenticate(user, password, Some(ip)).await {
            Ok(actor) => {
                let (grant_id, max) = match &actor {
                    Actor::Grant { grant, .. } => (grant.id.clone(), grant.max_sessions as usize),
                    Actor::User { .. } => return Ok(Auth::reject()),
                };

                if !self.shared.sessions.reserve(self.id, &grant_id, max) {
                    self.shared
                        .files
                        .grant_event(
                            &actor,
                            forge_core::audit_actions::FILE_SFTP_CONNECT,
                            AuditOutcome::Denied,
                            json!({ "peer": ip.to_string(), "reason": "session limit" }),
                        )
                        .await;
                    return Ok(Auth::reject());
                }

                self.shared
                    .files
                    .grant_event(
                        &actor,
                        forge_core::audit_actions::FILE_SFTP_CONNECT,
                        AuditOutcome::Success,
                        json!({ "peer": ip.to_string() }),
                    )
                    .await;
                self.actor = Some(actor);
                Ok(Auth::Accept)
            }
            Err(_) => {
                self.shared.throttle.fail(ip);
                Ok(Auth::reject())
            }
        }
    }

    async fn auth_succeeded(&mut self, session: &mut Session) -> Result<(), Self::Error> {
        self.shared.sessions.set_handle(self.id, session.handle());
        Ok(())
    }

    async fn channel_open_session(
        &mut self,
        channel: Channel<Msg>,
        reply: russh::server::ChannelOpenHandle,
        _session: &mut Session,
    ) -> Result<(), Self::Error> {
        let Some(Actor::Grant { grant, .. }) = &self.actor else { return Ok(()) };

        // Each session channel is a session: dropping `reply` refuses it.
        if !self.shared.sessions.open_channel(self.id, grant.max_sessions as usize) {
            let actor = self.actor.clone();
            if let Some(actor) = actor {
                let reason = json!({ "peer": self.peer.ip().to_string(), "reason": "session limit" });
                self.shared
                    .files
                    .grant_event(&actor, forge_core::audit_actions::FILE_SFTP_CONNECT, AuditOutcome::Denied, reason)
                    .await;
            }

            return Ok(());
        }

        self.counted.insert(channel.id());
        self.channels.insert(channel.id(), channel);
        reply.accept().await;

        Ok(())
    }

    async fn channel_close(&mut self, channel: ChannelId, _session: &mut Session) -> Result<(), Self::Error> {
        self.release(channel);
        Ok(())
    }

    async fn subsystem_request(
        &mut self,
        channel: ChannelId,
        name: &str,
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        let (Some(actor), true) = (self.actor.clone(), name == "sftp") else {
            session.channel_failure(channel)?;
            return Ok(());
        };

        let Some(ch) = self.channels.remove(&channel) else {
            session.channel_failure(channel)?;
            return Ok(());
        };

        let Some(handler) = sftp::SftpSession::new(self.shared.files.clone(), actor).await else {
            session.channel_failure(channel)?;
            return Ok(());
        };

        session.channel_success(channel)?;
        russh_sftp::server::run(ch.into_stream(), handler).await;

        Ok(())
    }

    async fn exec_request(
        &mut self,
        channel: ChannelId,
        _data: &[u8],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(channel)?;
        session.close(channel)?;

        // Closed by us: its slot is free now, whenever the client answers.
        self.release(channel);

        Ok(())
    }

    async fn shell_request(&mut self, channel: ChannelId, session: &mut Session) -> Result<(), Self::Error> {
        session.channel_failure(channel)?;
        session.close(channel)?;
        self.release(channel);

        Ok(())
    }

    #[allow(clippy::too_many_arguments, reason = "debt: a parameter struct replaces this list (refactor plan C5, R5)")]
    async fn pty_request(
        &mut self,
        channel: ChannelId,
        _term: &str,
        _col_width: u32,
        _row_height: u32,
        _pix_width: u32,
        _pix_height: u32,
        _modes: &[(russh::Pty, u32)],
        session: &mut Session,
    ) -> Result<(), Self::Error> {
        session.channel_failure(channel)?;
        Ok(())
    }
}
