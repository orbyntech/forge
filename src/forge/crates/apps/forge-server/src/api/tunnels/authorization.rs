//! Who may open a tunnel to what, checked again while it runs.

use forge_core::login_grants::LoginUse;
use forge_core::tunnels::{TunnelGrant, TunnelTargetKind};
use forge_core::*;

use crate::api::areas::Remote;
use crate::auth::{Caller, SignIn};
use forge_remote::tunnel_service::Wanted;
use forge_remote::tunnels::Tunnel;
use forge_remote_policy::Login;

use super::*;

/// Why a tunnel to one (target, node, port) is allowed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowance {
    /// The grant that allows it, when no role does.
    pub grant: Option<TunnelGrant>,
}

impl Allowance {
    /// The expiry a grant imposes on tunnels opened through it.
    pub(crate) fn cap(&self) -> Option<Timestamp> {
        self.grant.as_ref().map(|g| g.expires_at)
    }
}

/// Whether `caller` may tunnel to `port` of the target on `server`: a raw
/// port needs `network.tunnel.any` on the node; SSH `terminal.open` on the
/// node; an app or stack service `network.tunnel` on its environment; a
/// package `network.tunnel` on the node. Anything but a raw port may instead
/// be covered by an active grant to this user. Every check runs with the
/// caller's own context (MFA state), so the guardrails apply.
pub async fn allowance(
    state: &Remote,
    caller: &Caller,
    kind: TunnelTargetKind,
    target_ref: &str,
    environment_id: Option<EnvironmentId>,
    server: ServerId,
    port: u16,
) -> Option<Allowance> {
    let by_role = match kind {
        TunnelTargetKind::Raw => {
            return caller
                .can(Action::NetworkTunnelAny, EntityRef::server(server))
                .await
                .then_some(Allowance { grant: None });
        }
        TunnelTargetKind::Ssh => caller.can(Action::TerminalOpen, EntityRef::server(server)).await,
        TunnelTargetKind::App | TunnelTargetKind::Stack => match environment_id {
            Some(ns) => caller.can(Action::NetworkTunnel, EntityRef::new(EntityKind::Environment, ns)).await,
            None => false,
        },
        TunnelTargetKind::Package => caller.can(Action::NetworkTunnel, EntityRef::server(server)).await,
    };

    if by_role {
        return Some(Allowance { grant: None });
    }

    // Fails closed: a failed read allows nothing.
    let want = Wanted { kind, target_ref, server, port };
    let grant = state.tunnel_service.covering_grant(caller.session.user.id, &want).await?;

    Some(Allowance { grant: Some(grant) })
}

/// The login a tunnel to the node's own SSH port stands for: behind it Forge
/// sees neither the account nor the commands, so a login grant must allow it
/// (D-333). `None` when the port is not the node's SSH port.
pub(crate) async fn ssh_port_login(
    state: &Remote,
    user: UserId,
    kind: TunnelTargetKind,
    server: ServerId,
    port: u16,
) -> DomainResult<Option<Login<'static>>> {
    let ssh = match kind {
        TunnelTargetKind::Ssh => true,
        TunnelTargetKind::Raw | TunnelTargetKind::Package => {
            port == 22 || state.nodes.endpoint(server).await?.is_some_and(|e| e.port == port)
        }
        TunnelTargetKind::App | TunnelTargetKind::Stack => false,
    };

    Ok(ssh.then_some(Login { user, server, account: "", want: LoginUse::SshTunnel }))
}

/// Whether a tunnel's owner may still use it (the 15 s re-check): the
/// session lives and the role or grant that allowed it still holds.
pub(crate) async fn still_allowed(state: &Remote, caller: &Caller, session: &SignIn, t: &Tunnel) -> bool {
    if !session_alive(state, caller, session).await {
        return false;
    }

    let tg = &t.target;

    if allowance(state, caller, tg.kind, &tg.target_ref, tg.environment_id, t.server_id, t.port).await.is_none() {
        return false;
    }

    match ssh_port_login(state, caller.session.user.id, tg.kind, t.server_id, t.port).await {
        Ok(None) => true,
        Ok(Some(login)) => state.logins.still(&login).await,
        Err(e) => {
            tracing::warn!(error = %e, "a tunnel ends: its login grant could not be checked");
            false
        }
    }
}
