//! SSH access to nodes: settings, endpoints, the login policy and the CA.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use forge_core::model::SshEndpoint;
use forge_core::ports::{ServerRepository, SshEndpointRepository};
use forge_core::{Action, EntityRef, ServerId};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::api::areas::{Remote, RemoteState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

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

/// Whether the node accepts only certificates bound to it (D-069), from its
/// facts. Older agents do not report it.
pub(crate) async fn node_bound(state: &Remote, server: ServerId) -> bool {
    use forge_core::tags::FactsRepository;
    state
        .store
        .all_facts()
        .await
        .ok()
        .and_then(|f| f.get(&server).cloned())
        .is_some_and(|(v, _)| v.get("ssh_principals").and_then(serde_json::Value::as_bool) == Some(true))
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
    Ok(Json(SshInfo {
        endpoint: state.store.get_ssh_endpoint(id).await?,
        ca_public_key: state.ssh_ca.public_openssh(),
    }))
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
    let server = state.store.get_server(id).await.map_err(|_| ApiError::not_found("server not found"))?;
    let host = req.host.trim();
    if host.is_empty() || host.len() > 253 || host.chars().any(|c| c.is_whitespace() || c == '/') {
        return Err(ApiError::bad_request("invalid host"));
    }

    if req.port == 0 || !req.host_key_fingerprint.starts_with("SHA256:") {
        return Err(ApiError::bad_request("port and a SHA256 host-key fingerprint are required"));
    }

    if let Some(reason) =
        endpoint_belongs_to(&state, &caller, &server, host, req.port, &req.host_key_fingerprint).await?
    {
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

    let endpoint = SshEndpoint {
        server_id: id,
        host: host.to_owned(),
        port: req.port,
        host_key_fingerprint: req.host_key_fingerprint,
        updated_at: state.clock.now(),
    };
    state.store.put_ssh_endpoint(&endpoint).await?;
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

pub(crate) fn same_host(a: &str, b: &str) -> bool {
    let norm =
        |s: &str| s.trim().trim_start_matches('[').trim_end_matches(']').trim_end_matches('.').to_ascii_lowercase();
    norm(a) == norm(b)
}

/// The agent-reported address of a node (live, else the last saved facts).
pub(crate) fn agent_address(
    s: ServerId,
    facts: &std::collections::HashMap<ServerId, (serde_json::Value, forge_core::Timestamp)>,
) -> Option<String> {
    crate::facts::live_address(s).or_else(|| facts.get(&s).and_then(|(f, _)| f["address"].as_str()).map(str::to_owned))
}

/// Refuses an endpoint that points at another node: a host key pinned for
/// another node, another node's `host:port`, or another node's agent address
/// (unless this node shares it, behind the same NAT). When this node's agent
/// is online and reports its host keys, the fingerprint must be one of them.
/// Returns the reason when it refuses.
pub(crate) async fn endpoint_belongs_to(
    state: &Remote,
    caller: &Caller,
    server: &forge_core::model::Server,
    host: &str,
    port: u16,
    fingerprint: &str,
) -> ApiResult<Option<String>> {
    use forge_core::tags::FactsRepository;
    let others = state.store.list_servers(None).await?;
    let facts = state.store.all_facts().await?;
    let own_address = agent_address(server.id, &facts);

    for o in others.iter().filter(|o| o.id != server.id) {
        let name = o.display_name.clone().unwrap_or_else(|| o.hostname.clone());

        if let Ok(Some(e)) = state.store.get_ssh_endpoint(o.id).await {
            if e.host_key_fingerprint == fingerprint {
                return Ok(Some(format!("this host key is pinned for node {name}")));
            }

            if same_host(&e.host, host) && e.port == port {
                return Ok(Some(format!("{host}:{port} is the SSH endpoint of node {name}")));
            }
        }

        if let Some(addr) = agent_address(o.id, &facts)
            && same_host(&addr, host)
            && !own_address.as_deref().is_some_and(|own| same_host(own, &addr))
        {
            return Ok(Some(format!("{host} is the address of node {name}")));
        }
    }

    if server.status == forge_core::model::AgentStatus::Online
        && let Ok(r) = super::sites::run_as(
            state,
            caller.principal(),
            caller.ctx(),
            server.id,
            crate::jobs::agent_command::NodeCommand::CollectFacts,
            Duration::from_secs(20),
        )
        .await
    {
        let reported: Vec<String> = r
            .pointer("/result/ssh_host_keys")
            .and_then(serde_json::Value::as_array)
            .map(|k| k.iter().filter_map(serde_json::Value::as_str).filter_map(fingerprint_of).collect())
            .unwrap_or_default();

        if !reported.is_empty() && !reported.iter().any(|f| f == fingerprint) {
            return Ok(Some("this host key is not one of the keys the node's agent reports".into()));
        }
    }

    Ok(None)
}

pub(crate) fn fingerprint_of(line: &str) -> Option<String> {
    fingerprint(line)
}

pub async fn ca(State(state): State<RemoteState>, _caller: Caller) -> Json<serde_json::Value> {
    Json(json!({ "public_key": state.ssh_ca.public_openssh() }))
}
