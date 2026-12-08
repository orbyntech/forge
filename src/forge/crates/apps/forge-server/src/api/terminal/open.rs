//! Opening a terminal: the query, its controls, the command and the endpoint.

use std::time::Duration;

use axum::extract::ws::WebSocketUpgrade;
use axum::extract::{Path, Query, State};
use axum::http::HeaderMap;
use axum::response::Response;
use forge_core::model::SessionKind;
use forge_core::model::SshEndpoint;
use forge_core::ports::{ServerRepository, SshEndpointRepository};
use forge_core::remote::TermSize;
use forge_core::{Action, ServerId};
use serde::Deserialize;
use serde_json::json;

use crate::api::areas::{Remote, RemoteState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;
use forge_core::EntityRef;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TerminalQuery {
    pub login: String,
    #[serde(default = "default_cols")]
    pub cols: u32,
    #[serde(default = "default_rows")]
    pub rows: u32,
}
pub(crate) const fn default_cols() -> u32 {
    120
}
pub(crate) const fn default_rows() -> u32 {
    32
}

#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum Control {
    Auth { csrf: String },
    Resize { cols: u32, rows: u32 },
    Ping { t: Option<f64> },
    Exec { argv: Option<Vec<String>>, command: Option<String> },
    Eof,
}

/// Longest command (after quoting) an exec session accepts.
pub(crate) const MAX_COMMAND: usize = 64 * 1024;

/// Quotes one argument for the POSIX shell.
pub(crate) fn sh_quote(arg: &str) -> String {
    let plain = !arg.is_empty() && arg.bytes().all(|b| b.is_ascii_alphanumeric() || b"_@%+=:,./-".contains(&b));
    if plain { arg.to_owned() } else { format!("'{}'", arg.replace('\'', "'\\''")) }
}

/// The command line an exec frame asks for.
pub(crate) fn exec_command(argv: Option<Vec<String>>, command: Option<String>) -> Result<String, &'static str> {
    let cmd = match (argv, command) {
        (Some(a), None) if !a.is_empty() => a.iter().map(|x| sh_quote(x)).collect::<Vec<_>>().join(" "),
        (None, Some(c)) if !c.trim().is_empty() => c,
        _ => return Err("send either argv (a non-empty list) or command"),
    };

    if cmd.len() > MAX_COMMAND || cmd.contains('\0') {
        return Err("command too long or contains a NUL byte");
    }

    Ok(cmd)
}

/// Which client opens the socket. The CLI sends its bearer token in the
/// `Authorization` header; the console uses its cookie. Both at once is refused.
pub(crate) fn client_kind(caller: &Caller, headers: &HeaderMap) -> ApiResult<&'static str> {
    let bearer = crate::auth::bearer(headers).is_some();
    let cookie = crate::auth::cookie(headers, crate::auth::SESSION_COOKIE).is_some();
    if bearer && cookie {
        return Err(ApiError::bad_request("send either a bearer token or a session cookie, not both"));
    }

    Ok(if caller.session.session.kind == SessionKind::Bearer { "cli" } else { "console" })
}

pub async fn open(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: crate::request_origin::RequestOrigin,
    Path(id): Path<ServerId>,
    Query(q): Query<TerminalQuery>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    // Cross-site WebSocket hijacking guard.
    if !crate::request_origin::origin_header_ok(&state, &origin, &headers) {
        return Err(ApiError::forbidden("origin not allowed; open the console on the address you use"));
    }

    let client = client_kind(&caller, &headers)?;
    let (workspace, endpoint) = prepare(&state, &caller, id, &q, Action::TerminalOpen).await?;
    let size = TermSize { cols: q.cols, rows: q.rows }.clamped();
    let session =
        Session { state, caller, server_id: id, workspace, endpoint, login: q.login, size, client, container: None };

    Ok(ws.max_message_size(256 * 1024).on_upgrade(move |socket| session.run(socket)))
}

/// Checks and resolves what a session needs: a valid login, `action` on the
/// node (`terminal.open`, or `container.exec` for a container shell), root
/// only on node-bound nodes, and the node's SSH endpoint.
pub(crate) async fn prepare(
    state: &Remote,
    caller: &Caller,
    id: ServerId,
    q: &TerminalQuery,
    action: Action,
) -> ApiResult<(forge_core::WorkspaceId, SshEndpoint)> {
    if !valid_login(&q.login) {
        return Err(ApiError::bad_request("invalid login name"));
    }

    caller.authorize(action, EntityRef::server(id)).await?;

    if privileged_login(&q.login) && !node_bound(state, id).await {
        caller
            .audit_denied(
                action.as_str(),
                &EntityRef::server(id),
                None,
                "root on a node without node-bound certificates",
            )
            .await;
        return Err(ApiError::new(
            axum::http::StatusCode::CONFLICT,
            crate::error_codes::AGENT_UPDATE_REQUIRED,
            "this node's agent does not bind terminal certificates to the node, so a root certificate would also              work on other such nodes. Update the agent (Software → Updates → Agents), or sign in with another account",
        ));
    }

    let server = state.store.get_server(id).await.map_err(|_| ApiError::not_found("server not found"))?;

    let endpoint = match state.store.get_ssh_endpoint(id).await? {
        Some(e) => e,
        None => auto_endpoint(state, caller, &server).await?,
    };

    Ok((server.workspace_id, endpoint))
}

/// `SHA256:<base64>` of an OpenSSH public key line (`type base64 …`).
#[must_use]
pub fn fingerprint(pubkey_line: &str) -> Option<String> {
    use base64::Engine;
    let blob = pubkey_line.split_whitespace().nth(1)?;
    let raw = base64::engine::general_purpose::STANDARD.decode(blob).ok()?;
    let digest = ring::digest::digest(&ring::digest::SHA256, &raw);

    Some(format!("SHA256:{}", base64::engine::general_purpose::STANDARD_NO_PAD.encode(digest.as_ref())))
}

/// Nodes enrolled with the installer (not onboarded over SSH) have no SSH
/// endpoint yet: ask the node's own agent (mutually authenticated) for its
/// host key, and pin it with the node's address on port 22. Audited.
pub(crate) async fn auto_endpoint(
    state: &Remote,
    caller: &Caller,
    server: &forge_core::model::Server,
) -> ApiResult<SshEndpoint> {
    let none = || ApiError::conflict("no SSH endpoint configured for this node (node → SSH / Terminal → set endpoint)");

    if server.status != forge_core::model::AgentStatus::Online {
        return Err(none());
    }

    let r = super::sites::run_as(
        state,
        caller.principal(),
        caller.ctx(),
        server.id,
        crate::jobs::agent_command::NodeCommand::CollectFacts,
        Duration::from_secs(20),
    )
    .await
    .map_err(|_| none())?;
    let keys = r.pointer("/result/ssh_host_keys").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();

    let Some(fp) = keys.iter().filter_map(serde_json::Value::as_str).find_map(fingerprint) else {
        return Err(ApiError::conflict(
            "this node did not report an SSH host key (is OpenSSH installed?); set the endpoint by hand under node → SSH",
        ));
    };

    let endpoint = SshEndpoint {
        server_id: server.id,
        host: super::ingress::node_address(state, server).await,
        port: 22,
        host_key_fingerprint: fp,
        updated_at: state.clock.now(),
    };
    state.store.put_ssh_endpoint(&endpoint).await?;
    caller
        .audit(
            forge_core::audit_actions::SERVER_SSH_ENDPOINT,
            &EntityRef::server(server.id),
            Some(server.workspace_id),
            json!({ "host": endpoint.host, "port": endpoint.port, "host_key": endpoint.host_key_fingerprint, "source": "agent" }),
        )
        .await;

    Ok(endpoint)
}
