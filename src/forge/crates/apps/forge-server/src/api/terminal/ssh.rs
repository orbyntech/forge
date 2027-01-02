//! SSH access to nodes: settings, endpoints, the login policy and the CA.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use forge_core::model::{SshEndpoint, User};
use forge_core::{Action, EntityRef, ServerId};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::RemoteState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use forge_remote::remote_nodes::Candidate;

/// Certificates outlive the handshake only briefly; the session itself is
/// bounded by the idle timeout.
pub(crate) const CERT_TTL: Duration = Duration::from_secs(300);
pub(crate) const IDLE_TIMEOUT: Duration = Duration::from_secs(30 * 60);
pub(crate) const AUTH_TIMEOUT: Duration = Duration::from_secs(10);
/// Hard limit for one terminal session.
pub const MAX_LIFETIME: Duration = Duration::from_secs(12 * 3600);
/// How often an open terminal re-checks the session and `terminal.open`.
pub(crate) const RECHECK: Duration = Duration::from_secs(30);

/// The certificate principal for `login` on a node: `forge.<server_id>.<login>`
/// when the node accepts only certificates bound to it (D-069; the agent's
/// `forge-agent-helper ssh-principals` prints the same), the bare login for
/// nodes set up before that.
pub(crate) fn cert_principal(server_id: &str, login: &str, bound: bool) -> String {
    if bound { format!("forge.{server_id}.{login}") } else { login.to_owned() }
}

/// Who a person is in a certificate's key id, which `sshd` writes to its own
/// log at the login: their user name or address, else the name shown. Only
/// characters that cannot split the id or a line of the log.
pub(crate) fn name_in_key(user: &User) -> String {
    let name = user.username.as_deref().or(user.email.as_deref()).unwrap_or(&user.display_name);
    let safe = |c: char| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | '@' | '+') { c } else { '_' };

    name.chars().take(64).map(safe).collect()
}

/// Logins refused on nodes without node-bound certificates: a certificate
/// for a bare `root` principal would work on every such node that trusts the
/// Forge CA, not only the one the user may open (#13 inventory).
pub(crate) fn privileged_login(login: &str) -> bool {
    login == "root"
}

/// POSIX login names: what sshd accepts as a principal.
pub(crate) fn valid_login(login: &str) -> bool {
    !login.is_empty()
        && login.len() <= 32
        && login.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        && !login.starts_with('-')
}

#[derive(Debug, Serialize)]
pub struct SshInfo {
    pub endpoint: Option<SshEndpoint>,
    /// Add to the node's `TrustedUserCAKeys` (the installer does this).
    pub ca_public_key: String,
}

pub async fn get_ssh(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<SshInfo>> {
    caller.authorize(Action::View, EntityRef::server(id)).await?;
    Ok(Json(SshInfo { endpoint: state.nodes.endpoint(id).await?, ca_public_key: state.ssh_ca.public_openssh() }))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PutSsh {
    pub host: String,
    pub port: u16,
    /// Fingerprint the user confirmed after `POST /nodes/probe`.
    pub host_key_fingerprint: String,
}

pub async fn put_ssh(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<PutSsh>,
) -> ApiResult<Json<SshEndpoint>> {
    caller.authorize(Action::ServerManage, EntityRef::server(id)).await?;

    // Where root terminals for this node connect to: as strong as running a
    // command on it (MFA).
    caller.authorize(Action::ServerCommand, EntityRef::server(id)).await?;
    let server = state.nodes.node(id).await.map_err(|_| ApiError::not_found("server not found"))?;
    let host = req.host.trim();
    if host.is_empty() || host.len() > 253 || host.chars().any(|c| c.is_whitespace() || c == '/') {
        return Err(ApiError::bad_request("invalid host"));
    }

    if req.port == 0 || !req.host_key_fingerprint.starts_with("SHA256:") {
        return Err(ApiError::bad_request("port and a SHA256 host-key fingerprint are required"));
    }

    let candidate = Candidate { host, port: req.port, fingerprint: &req.host_key_fingerprint };
    if let Some(reason) = state.nodes.endpoint_conflict(caller.principal(), caller.ctx(), &server, &candidate).await? {
        caller
            .audit_denied(
                forge_core::audit_actions::SERVER_SSH_ENDPOINT,
                &EntityRef::server(id),
                Some(server.workspace_id),
                &reason,
            )
            .await;
        return Err(ApiError::bad_request(reason));
    }

    let endpoint = state.nodes.pin(id, host, req.port, req.host_key_fingerprint).await?;
    caller
        .audit(
            forge_core::audit_actions::SERVER_SSH_ENDPOINT,
            &EntityRef::server(id),
            Some(server.workspace_id),
            json!({ "host": endpoint.host, "port": endpoint.port, "host_key": endpoint.host_key_fingerprint }),
        )
        .await;

    Ok(Json(endpoint))
}

pub async fn ca(State(state): State<RemoteState>, _caller: Caller) -> Json<serde_json::Value> {
    Json(json!({ "public_key": state.ssh_ca.public_openssh() }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_cannot_break_out_of_the_key_id() {
        let mut user = User {
            id: forge_core::UserId::new(),
            username: Some("ann".into()),
            email: Some("ann@example.com".into()),
            display_name: "Ann: a\nb".into(),
            password_hash: None,
            totp_secret_sealed: None,
            oidc_subject: None,
            disabled: false,
            created_at: forge_core::Timestamp(0),
        };
        assert_eq!(name_in_key(&user), "ann");
        user.username = None;
        assert_eq!(name_in_key(&user), "ann@example.com");
        user.email = None;
        assert_eq!(name_in_key(&user), "Ann__a_b");
    }
}
