//! Direct tunnels (#35 phase 2): SSH certificates, control and connect.

use std::sync::atomic::Ordering;
use std::time::Duration;

use axum::Json;
use axum::extract::ws::{Message, WebSocketUpgrade};
use axum::extract::{Path, State};
use axum::http::HeaderMap;
use axum::response::Response;
use forge_core::model::SessionKind;
use forge_core::*;
use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};

use crate::api::areas::{Remote, RemoteState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::request_origin::RequestOrigin;
use crate::service_ports::LOOPBACK;
use crate::tunnels::Tunnel;

use super::*;

/// Certificates for direct tunnels only need to outlive the SSH handshake.
pub(crate) const DIRECT_CERT_TTL: Duration = Duration::from_secs(60);
/// The node account direct tunnels log in as (the agent's
/// `ssh_principals::TUNNEL_USER`).
pub(crate) const TUNNEL_USER: &str = "forge-tunnel";

/// The SSH endpoint direct tunnels to `server` use: the node must report
/// `ssh_tunnel` (its sshd limits tunnel logins to one destination) and have
/// an endpoint with a pinned host key.
pub(crate) async fn direct_endpoint(state: &Remote, server: ServerId) -> ApiResult<forge_core::model::SshEndpoint> {
    use forge_core::ports::SshEndpointRepository;
    use forge_core::tags::FactsRepository;
    let ready = || async {
        let facts = state.store.all_facts().await?;
        DomainResult::Ok(
            facts.get(&server).is_some_and(|(v, _)| v.get("ssh_tunnel").and_then(Value::as_bool) == Some(true)),
        )
    };

    // Stored facts can predate the node's setup (they are refreshed daily
    // and on agent updates, which race the helper): ask the node once more.
    let mut is_ready = ready().await?;
    if !is_ready && state.tunnels.may_refresh_facts(server, state.clock.now()) {
        if let Err(e) = crate::facts::collect(state, server).await {
            tracing::debug!(error = %e, "facts refresh for a direct tunnel failed");
        }

        is_ready = ready().await?;
    }

    if !is_ready {
        return Err(ApiError::conflict(
            "this node is not set up for direct tunnels (it needs the browser terminal and a current agent); open the tunnel without --direct",
        ));
    }

    state.store.get_ssh_endpoint(server).await?.ok_or_else(|| {
        ApiError::conflict("this node has no SSH endpoint with a pinned host key; set one on the node's Terminal page")
    })
}

/// What the CLI needs for one direct connection. The private key is for
/// this connection only and is never stored.
#[derive(Debug, serde::Serialize, schemars::JsonSchema)]
pub struct DirectCert {
    /// The node's SSH endpoint and its pinned host key.
    pub host: String,
    pub port: u16,
    pub host_key_fingerprint: String,
    /// The account to log in as.
    pub user: String,
    /// The destination to forward to, as the node sees it.
    pub dial_ip: String,
    pub dial_port: u16,
    pub key_openssh: String,
    pub cert_openssh: String,
}

/// `POST /api/v1/tunnels/{id}/ssh-cert`: a certificate for one direct
/// connection, after the same access re-check the control socket makes.
pub async fn ssh_cert(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: RequestOrigin,
    Path(id): Path<String>,
    headers: HeaderMap,
) -> ApiResult<Json<DirectCert>> {
    person(&caller, &origin, &headers, &state)?;
    let t = owned(&state, &caller, &id)?;
    if !t.direct {
        return Err(ApiError::conflict("this tunnel relays through the server; it was not opened with --direct"));
    }

    if !t.claimed {
        return Err(ApiError::conflict("hold the tunnel's control socket first"));
    }

    let resource = EntityRef::server(t.server_id);
    let session = caller.session.session.id_hash.clone();
    if state.clock.now() >= t.expires_at || !still_allowed(&state, &caller, &session, &t).await {
        caller
            .audit_denied(
                forge_core::audit_actions::NETWORK_TUNNEL_DIRECT,
                &resource,
                Some(t.workspace_id),
                "access withdrawn or tunnel expired",
            )
            .await;
        return Err(ApiError::forbidden("this tunnel is no longer allowed"));
    }

    let endpoint = direct_endpoint(&state, t.server_id).await?;
    let ip: std::net::IpAddr =
        t.target.dial_ip.parse().map_err(|_| ApiError::conflict("this target has no address to forward to"))?;
    let principal = format!("forge.{}.{TUNNEL_USER}", t.server_id);
    let key_id = format!("forge-tunnel/{}/{ip}/{}", t.id, t.port);
    let cert = state.ssh_ca.issue_tunnel(&principal, &key_id, DIRECT_CERT_TTL)?;
    t.last_activity.store(state.clock.now().0, Ordering::Relaxed);
    caller
        .audit(
            forge_core::audit_actions::NETWORK_TUNNEL_DIRECT,
            &resource,
            Some(t.workspace_id),
            json!({
                "tunnel": t.id, "port": t.port, "dial_ip": t.target.dial_ip,
                "ssh": format!("{}:{}", endpoint.host, endpoint.port),
            }),
        )
        .await;

    Ok(Json(DirectCert {
        host: endpoint.host,
        port: endpoint.port,
        host_key_fingerprint: endpoint.host_key_fingerprint,
        user: TUNNEL_USER.to_owned(),
        dial_ip: t.target.dial_ip.clone(),
        dial_port: t.port,
        key_openssh: cert.key_openssh,
        cert_openssh: cert.cert_openssh,
    }))
}

pub(crate) fn owned(state: &Remote, caller: &Caller, id: &str) -> ApiResult<Tunnel> {
    state
        .tunnels
        .get(id)
        .filter(|t| t.user_id == caller.session.user.id)
        .ok_or_else(|| ApiError::not_found("no open tunnel with this id"))
}

/// `GET /api/v1/tunnels/{id}/control` (WebSocket): holds the tunnel open.
pub async fn control(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: RequestOrigin,
    Path(id): Path<String>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    person(&caller, &origin, &headers, &state)?;

    if caller.session.session.kind != SessionKind::Bearer {
        return Err(ApiError::forbidden("tunnels are opened with the forge CLI"));
    }

    let t = owned(&state, &caller, &id)?;
    let mut revoked = state.tunnels.claim(&id).ok_or_else(|| ApiError::conflict("this tunnel is already held"))?;

    Ok(ws.max_message_size(MAX_FRAME).on_upgrade(move |mut socket| async move {
        let idle_ms = i64::from(state.config.tunnels.idle_timeout_secs) * 1000;
        let mut session = caller.session.session.id_hash.clone();
        let mut recheck = tokio::time::interval(RECHECK);
        recheck.tick().await;
        let _ = socket.send(Message::Text(json!({ "type": "open", "tunnel": view(&t) }).to_string().into())).await;

        let reason: &'static str = loop {
            let remaining = Duration::from_millis(u64::try_from(t.expires_at.0 - state.clock.now().0).unwrap_or(0));
            let deadline = tokio::time::Instant::now() + remaining.min(MAX_SLEEP);
            tokio::select! {
                _ = revoked.changed() => break revoked.borrow().unwrap_or("closed"),
                () = tokio::time::sleep_until(deadline) => {
                    if state.clock.now() >= t.expires_at {
                        break "expired";
                    }
                }
                _ = recheck.tick() => {
                    if state.clock.now() >= t.expires_at {
                        break "expired";
                    }
                    if !still_allowed(&state, &caller, &session, &t).await {
                        break "access_withdrawn";
                    }
                    let now = state.clock.now().0;
                    let current = state.tunnels.get(&id);
                    let quiet = current.as_ref().is_some_and(|c| c.connections == 0 && now - c.last_activity.load(Ordering::Relaxed) >= idle_ms);
                    if quiet {
                        break "idle";
                    }
                }
                msg = socket.recv() => match msg {
                    None | Some(Err(_) | Ok(Message::Close(_))) => break "client_closed",
                    // The CLI refreshed its sign-in: follow the new session, so a
                    // token rotation does not end the tunnel, and revoking the
                    // sign-in still does.
                    Some(Ok(Message::Text(text))) => {
                        if let Some(next) = refreshed(&state, &caller, text.as_str()).await {
                            session = next;
                        } else if t.direct
                            && serde_json::from_str::<Value>(text.as_str()).is_ok_and(|v| v["type"] == "active")
                        {
                            // A direct tunnel's connections run outside this
                            // server; the CLI reports them so idleness holds.
                            if let Some(cur) = state.tunnels.get(&id) {
                                cur.last_activity.store(state.clock.now().0, Ordering::Relaxed);
                            }
                        }
                    }
                    Some(Ok(_)) => {}
                },
            }
        };

        let closed = end_tunnel(&state, &id, reason).await.unwrap_or(t);
        let (up, down) = closed.bytes();
        let _ = socket.send(Message::Text(json!({ "type": "closed", "reason": reason }).to_string().into())).await;
        let _ = socket.close().await;
        caller
            .audit(
                forge_core::audit_actions::NETWORK_TUNNEL_CLOSE,
                &EntityRef::server(closed.server_id),
                Some(closed.workspace_id),
                json!({
                    "tunnel": closed.id,
                    "target": target_json(&closed.target),
                    "port": closed.port,
                    "reason": reason,
                    "bytes_up": up,
                    "bytes_down": down,
                    "duration_ms": state.clock.now().0 - closed.started_at.0,
                }),
            )
            .await;
    }))
}

/// `GET /api/v1/tunnels/{id}/connect` (WebSocket): one TCP connection.
pub async fn connect(
    State(state): State<RemoteState>,
    caller: Caller,
    origin: RequestOrigin,
    Path(id): Path<String>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> ApiResult<Response> {
    person(&caller, &origin, &headers, &state)?;
    let t = owned(&state, &caller, &id)?;
    let slot = state.tunnels.connect(&id, limits(&state)).map_err(|r| refusal(&r))?;
    let mut revoked = state.tunnels.watch(&id).ok_or_else(|| ApiError::not_found("no open tunnel with this id"))?;

    Ok(ws.max_message_size(MAX_FRAME).on_upgrade(move |socket| async move {
        let _slot = slot;
        let (mut tx, mut rx) = socket.split();
        let now = state.clock.now();
        let (conn, token, node_rx) = state.tunnels.expect_dial(&id, t.server_id, now);
        let cmd = forge_proto::Command::TunnelOpen(forge_proto::messages::TunnelOpen {
            connection_id: conn,
            port: u32::from(t.port),
            // The signed copy of what this tunnel may reach: its one port.
            allowed_ports: vec![u32::from(t.port)],
            stream_token: token,
            idle_secs: state.config.tunnels.idle_timeout_secs,
            expires_at_ms: t.expires_at.0,
            dial_ip: if t.target.dial_ip == LOOPBACK { String::new() } else { t.target.dial_ip.clone() },
        });
        let (body, signed) = state.signer.issue(
            &t.server_id.to_string(),
            &caller.principal().to_string(),
            cmd,
            now,
            Duration::from_secs(60),
        );

        if let Err(e) = state.hub.enqueue(t.server_id, &body.operation_id, signed) {
            let _ = tx.send(Message::Close(None)).await;
            tracing::debug!(error = %e, "tunnel command not queued");

            return;
        }

        // The node dials back, or reports why it could not.
        let mut node_rx = node_rx;
        let node = tokio::select! {
            r = tokio::time::timeout(DIAL_WAIT, &mut node_rx) => r.ok().and_then(Result::ok),
            res = state.hub.wait(&body.operation_id, DIAL_WAIT) => match res {
                Some(r) if !r.ok => {
                    let text = json!({ "type": "error", "message": r.error }).to_string();
                    let _ = tx.send(Message::Text(text.into())).await;
                    None
                }
                _ => tokio::time::timeout(DIAL_WAIT, node_rx).await.ok().and_then(Result::ok),
            },
        };

        let Some(node) = node else {
            let _ = tx.send(Message::Close(None)).await;
            return;
        };

        // Each direction ends on its own (half-close): `{"type": "eof"}` from
        // the CLI ends the stream to the node; the end of the node's stream is
        // passed on as `eof`. The connection closes when both have ended.
        let mut to_node = Some(node.to_node);
        let mut from_node = node.from_node.into_data_stream();
        let (up, down, last) = (t.bytes_up.clone(), t.bytes_down.clone(), t.last_activity.clone());
        let (mut client_done, mut node_done) = (false, false);

        while !(client_done && node_done) {
            tokio::select! {
                _ = revoked.changed() => break,
                m = rx.next(), if !client_done => match m {
                    Some(Ok(Message::Binary(b))) => {
                        up.fetch_add(b.len() as u64, Ordering::Relaxed);
                        last.store(state.clock.now().0, Ordering::Relaxed);
                        let sent = match &to_node {
                            Some(n) => n.send(b).await.is_ok(),
                            None => false,
                        };
                        if !sent {
                            break;
                        }
                    }
                    Some(Ok(Message::Text(t))) if t.as_str().contains("\"eof\"") => {
                        client_done = true;
                        to_node = None;
                    }
                    None | Some(Err(_) | Ok(Message::Close(_))) => break,
                    Some(Ok(_)) => {}
                },
                d = from_node.next(), if !node_done => match d {
                    // An HTTP/2 stream can end with an empty data frame.
                    Some(Ok(b)) if b.is_empty() => {}
                    Some(Ok(b)) => {
                        down.fetch_add(b.len() as u64, Ordering::Relaxed);
                        last.store(state.clock.now().0, Ordering::Relaxed);
                        if tx.send(Message::Binary(b)).await.is_err() {
                            break;
                        }
                    }
                    _ => {
                        node_done = true;
                        let eof = json!({ "type": "eof" }).to_string();
                        if tx.send(Message::Text(eof.into())).await.is_err() {
                            break;
                        }
                    }
                },
            }
        }

        drop(to_node);
        let _ = tx.send(Message::Close(None)).await;
    }))
}
