//! Port tunnels' records and grants (D-091, D-100): the rows that keep
//! tunnel history and survive a restart, the explicit grants, and the
//! sign-in checks a running tunnel repeats. The live sockets are the
//! [`Tunnels`] registry this service shares with the agent hub.
//! Authorization and audit stay with the caller.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::model::{Session, User};
use forge_core::ports::{ApiKeyRepository, SessionRepository, UserRepository};
use forge_core::tunnels::{TunnelGrant, TunnelGrantRepository, TunnelRecord, TunnelRepository, TunnelTargetKind};
use forge_core::{Clock, DomainError, DomainResult, ServerId, TunnelGrantId, UserId, WorkspaceId};

use crate::tunnels::{Limits, NewTunnel, Refusal, Tunnel, Tunnels};

/// Display names of users by id.
pub type UserNames = HashMap<UserId, String>;

/// The ports [`TunnelService`] reads and writes.
#[derive(Debug)]
pub struct TunnelPorts {
    pub rows: Arc<dyn TunnelRepository>,
    pub grants: Arc<dyn TunnelGrantRepository>,
    pub users: Arc<dyn UserRepository>,
    pub sessions: Arc<dyn SessionRepository>,
    pub api_keys: Arc<dyn ApiKeyRepository>,
    pub clock: Arc<dyn Clock>,
}

/// Tunnel rows, grants and the owner checks of running tunnels.
#[derive(Debug)]
pub struct TunnelService {
    registry: Tunnels,
    rows: Arc<dyn TunnelRepository>,
    grants: Arc<dyn TunnelGrantRepository>,
    users: Arc<dyn UserRepository>,
    sessions: Arc<dyn SessionRepository>,
    api_keys: Arc<dyn ApiKeyRepository>,
    clock: Arc<dyn Clock>,
}

/// Why a tunnel did not open.
#[derive(Debug)]
pub enum OpenError {
    /// A limit, or the tunnel is gone.
    Refused(Refusal),
    /// Its row could not be written; the tunnel was closed again.
    Store(DomainError),
}

/// A grant revoked, with the open tunnels it allowed, now closed.
#[derive(Debug)]
pub struct Revoked {
    pub grant: TunnelGrant,
    pub closed: Vec<String>,
}

impl TunnelService {
    /// Records and grants through `ports`; live tunnels in `registry`.
    #[must_use]
    pub fn new(registry: Tunnels, ports: TunnelPorts) -> Self {
        let TunnelPorts { rows, grants, users, sessions, api_keys, clock } = ports;

        Self { registry, rows, grants, users, sessions, api_keys, clock }
    }

    /// Opens a tunnel in the registry and writes its row. When the row
    /// cannot be written the tunnel is closed again (compensates).
    pub async fn open(&self, new: NewTunnel, limits: Limits) -> Result<Tunnel, OpenError> {
        let t = self.registry.open(new, limits).map_err(OpenError::Refused)?;

        if let Err(e) = self.rows.put_tunnel(&record(&t)).await {
            self.registry.close_with(&t.id, "closed");
            return Err(OpenError::Store(e));
        }

        Ok(t)
    }

    /// Ends a tunnel everywhere: the registry (every leg closes) and its
    /// row. A row that cannot be closed is logged; restart recovery closes it.
    pub async fn end(&self, id: &str, reason: &'static str) -> Option<Tunnel> {
        let t = self.registry.close_with(id, reason)?;
        let (up, down) = t.bytes();
        if let Err(e) = self.rows.close_tunnel(id, self.clock.now(), reason, up, down).await {
            tracing::warn!(error = %e, tunnel = id, "tunnel row not closed");
        }

        Some(t)
    }

    /// Closed tunnels of `user` (everyone's for `None`), at most `limit`
    /// rows. A row still open but gone from the registry was never claimed
    /// (dropped after 30 s): it is closed as `unclaimed` now and left out.
    pub async fn history(&self, user: Option<UserId>, limit: u32) -> DomainResult<Vec<TunnelRecord>> {
        let rows = self.rows.list_tunnels(user, limit).await?;
        let mut closed = Vec::with_capacity(rows.len());

        for r in rows {
            if r.closed_at.is_none() {
                if self.registry.get(&r.id).is_none() {
                    // Best effort: the next listing tries again.
                    let _ =
                        self.rows.close_tunnel(&r.id, self.clock.now(), "unclaimed", r.bytes_up, r.bytes_down).await;
                }

                continue;
            }

            closed.push(r);
        }

        Ok(closed)
    }

    /// The active grant to `user` that covers this target, node and port.
    /// Fails closed: a failed read finds none.
    pub async fn covering_grant(&self, user: UserId, want: &Wanted<'_>) -> Option<TunnelGrant> {
        let now = self.clock.now();
        let grants = self.grants.list_tunnel_grants(Some(user)).await.ok()?;

        grants.into_iter().find(|g| g.covers(user, want.kind, want.target_ref, want.server, want.port, now))
    }

    /// Grants of one user, or every grant, newest first.
    pub async fn grants(&self, user: Option<UserId>) -> DomainResult<Vec<TunnelGrant>> {
        self.grants.list_tunnel_grants(user).await
    }

    /// Saves a new grant.
    pub async fn put_grant(&self, grant: &TunnelGrant) -> DomainResult<()> {
        self.grants.put_tunnel_grant(grant).await
    }

    /// Revokes the grant `id` of workspace `ws` (once) and closes every open
    /// tunnel it allowed. `None` when there is no such grant.
    pub async fn revoke_grant(&self, ws: WorkspaceId, id: TunnelGrantId) -> DomainResult<Option<Revoked>> {
        let Some(mut grant) = self.grants.get_tunnel_grant(id).await?.filter(|g| g.workspace_id == ws) else {
            return Ok(None);
        };

        if grant.revoked_at.is_none() {
            grant.revoked_at = Some(self.clock.now());
            self.grants.put_tunnel_grant(&grant).await?;
        }

        let closed: Vec<String> =
            self.registry.list().into_iter().filter(|t| t.target.grant_id == Some(id)).map(|t| t.id).collect();

        for t in &closed {
            self.end(t, "access_withdrawn").await;
        }

        Ok(Some(Revoked { grant, closed }))
    }

    /// One user.
    pub async fn user(&self, id: UserId) -> DomainResult<User> {
        self.users.get_user(id).await
    }

    /// Display names of users, for lists.
    pub async fn user_names(&self) -> DomainResult<UserNames> {
        Ok(self
            .users
            .list_users()
            .await?
            .into_iter()
            .map(|u| (u.id, u.username.clone().or_else(|| u.email.clone()).unwrap_or_else(|| u.id.to_string())))
            .collect())
    }

    /// The sign-in session stored under `hash`.
    pub async fn session(&self, hash: &str) -> DomainResult<Option<Session>> {
        self.sessions.get_session(hash).await
    }

    /// Whether `user` is enabled and still holds the unexpired API key `key`.
    pub async fn key_alive(&self, user: UserId, key: &str) -> bool {
        let now = self.clock.now();
        let enabled = self.users.get_user(user).await.is_ok_and(|u| !u.disabled);

        enabled
            && self
                .api_keys
                .list_api_keys(user)
                .await
                .is_ok_and(|keys| keys.iter().any(|k| k.id == key && k.expires_at.is_none_or(|e| e > now)))
    }

    /// Whether the session stored under `hash` exists and has not expired.
    pub async fn session_alive(&self, hash: &str) -> bool {
        let now = self.clock.now();

        matches!(self.sessions.get_session(hash).await, Ok(Some(s)) if s.expires_at > now)
    }
}

/// What a tunnel reaches: the target, the node and the port.
#[derive(Debug, Clone, Copy)]
pub struct Wanted<'a> {
    pub kind: TunnelTargetKind,
    pub target_ref: &'a str,
    pub server: ServerId,
    pub port: u16,
}

/// The row of an open tunnel.
pub fn record(t: &Tunnel) -> TunnelRecord {
    let (up, down) = t.bytes();
    TunnelRecord {
        id: t.id.clone(),
        workspace_id: t.workspace_id,
        user_id: t.user_id,
        server_id: t.server_id,
        target_kind: t.target.kind,
        target_ref: t.target.target_ref.clone(),
        label: t.target.label.clone(),
        port: t.port,
        dial_ip: t.target.dial_ip.clone(),
        bind: t.bind.clone(),
        grant_id: t.target.grant_id,
        opened_at: t.started_at,
        expires_at: t.expires_at,
        closed_at: None,
        close_reason: None,
        bytes_up: up,
        bytes_down: down,
    }
}
