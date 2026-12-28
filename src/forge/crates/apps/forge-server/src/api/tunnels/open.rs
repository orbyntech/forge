//! `POST /tunnels`: opening a tunnel.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use forge_core::Action;
use forge_core::tunnels::TunnelTargetKind;
use serde::Deserialize;
use serde_json::json;

use crate::api::areas::RemoteState;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};
use crate::request_origin::RequestOrigin;
use forge_remote::tunnel_service::OpenError as TunnelOpenError;
use forge_remote::tunnels::{NewTunnel, Target};

use super::*;
use forge_core::EntityRef;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct OpenRequest {
    pub target: TargetSpec,
    /// The address the CLI listens on, for the audit log.
    #[serde(default)]
    pub bind: String,
    /// Lifetime in minutes; the default is `[tunnels] default_lifetime_hours`.
    #[serde(default)]
    pub lifetime_minutes: Option<u32>,
    /// No expiry: `[tunnels] allow_never_expiry` and `access.manage`.
    #[serde(default)]
    pub never_expires: bool,
    /// Connect straight to the node's SSH instead of relaying through this
    /// server (#35 phase 2). The node must report `ssh_tunnel` and have an
    /// SSH endpoint with a pinned host key.
    #[serde(default)]
    pub direct: bool,
    /// Why the tunnel is needed, for the audit log. Required for a raw port,
    /// which no service in the catalogue explains.
    #[serde(default)]
    pub reason: Option<String>,
}

/// The longest reason kept, in characters.
const MAX_REASON: usize = 200;

/// The reason as the audit log gets it; `None` when it says nothing.
fn reason(given: Option<&str>) -> Option<String> {
    let text: String = given?.chars().filter(|c| !c.is_control()).take(MAX_REASON).collect();

    Some(text.trim().to_owned()).filter(|t| !t.is_empty())
}

/// `POST /api/v1/tunnels`.
pub async fn open(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: RequestOrigin,
    Ws(ws): Ws,
    headers: HeaderMap,
    Json(req): Json<OpenRequest>,
) -> ApiResult<Response> {
    person(&caller, &origin, &headers, &state)?;
    let hits = state.targets.resolve(ws, &req.target, true).await?;
    let [entry] = hits.as_slice() else { return Ok(ambiguous(&hits)) };
    let server = state.targets.node(entry.server_id).await?;
    let resource = EntityRef::server(server.id);
    let raw = entry.kind == TunnelTargetKind::Raw;

    let Some(allowed) =
        allowance(&state, &caller, entry.kind, &entry.id, entry.environment_id, entry.server_id, entry.port).await
    else {
        let why = match entry.kind {
            TunnelTargetKind::Raw => "raw ports need `network.tunnel.any` on the node (MFA)".to_owned(),
            TunnelTargetKind::Ssh => "SSH tunnels need `terminal.open` on the node (MFA) or a tunnel grant".to_owned(),
            _ => format!(
                "no role on the service's environment allows `network.tunnel` to {} (MFA), and no grant covers it",
                entry.label
            ),
        };

        caller
            .audit_denied(
                forge_core::audit_actions::NETWORK_TUNNEL_OPEN,
                &resource,
                Some(server.workspace_id),
                &format!("{} port {}: {why}", entry.label, entry.port),
            )
            .await;

        return Err(ApiError::forbidden(why));
    };

    let login = ssh_port_login(&state, caller.session.user.id, entry.kind, server.id, entry.port).await?;

    if let Some(login) = login {
        crate::api::terminal::granted(&state, &caller, &login, Action::TerminalOpen).await?;
    }

    let reason = reason(req.reason.as_deref());

    if raw && reason.is_none() {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            crate::error_codes::REASON_REQUIRED,
            "a tunnel to a raw port needs a `reason` for the audit log (`forge tunnel open … --reason \"<why>\"`)",
        ));
    }

    let expires_at = expiry(
        &state,
        &caller,
        ws,
        "network.tunnel.open",
        &resource,
        req.lifetime_minutes,
        req.never_expires,
        allowed.cap(),
    )
    .await?;

    if req.direct {
        direct_endpoint(&state, server.id).await?;
    }

    let bind: String = req.bind.chars().filter(|c| !c.is_control()).take(64).collect();
    let u = &caller.session.user;
    let name = u.username.clone().or_else(|| u.email.clone()).unwrap_or_else(|| u.id.to_string());
    let target = Target {
        kind: entry.kind,
        target_ref: entry.id.clone(),
        name: entry.name.clone(),
        label: entry.label.clone(),
        environment_id: entry.environment_id,
        role: entry.role.clone(),
        dial_ip: entry.dial_ip.clone(),
        grant_id: allowed.grant.as_ref().map(|g| g.id),
    };
    let now = state.clock.now();

    let t = match state
        .tunnel_service
        .open(
            NewTunnel {
                workspace_id: server.workspace_id,
                user_id: u.id,
                user: name,
                server_id: server.id,
                server: entry.server.clone(),
                target,
                port: entry.port,
                bind: bind.clone(),
                direct: req.direct,
                now,
                expires_at,
            },
            limits(&state),
        )
        .await
    {
        Ok(t) => t,
        Err(TunnelOpenError::Refused(r)) => return Err(refusal(&r)),
        Err(TunnelOpenError::Store(e)) => return Err(e.into()),
    };

    caller
        .audit(
            forge_core::audit_actions::NETWORK_TUNNEL_OPEN,
            &resource,
            Some(server.workspace_id),
            json!({
                "tunnel": t.id, "target": target_json(&t.target), "port": t.port, "dial_ip": t.target.dial_ip,
                "bind": bind, "raw": raw, "reason": reason, "direct": t.direct, "grant": t.target.grant_id, "expires_at": expiry_json(t.expires_at),
                "via_api_key": caller.via_api_key(),
            }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(view(&t))).into_response())
}
