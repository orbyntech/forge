//! Response shapes of tunnels and their records.

use forge_core::tunnels::{TunnelRecord, TunnelRepository, TunnelTargetKind};
use forge_core::*;
use serde_json::{Value, json};

use crate::api::areas::Remote;
use crate::tunnels::{Target, Tunnel};

use super::*;

pub(crate) fn target_json(t: &Target) -> Value {
    let service = (t.kind == TunnelTargetKind::Stack).then(|| t.target_ref.rsplit('/').next().unwrap_or_default());
    json!({
        "kind": t.kind,
        "ref": t.target_ref,
        "name": t.name,
        "label": t.label,
        "environment_id": t.environment_id,
        "service": service,
    })
}

pub(crate) fn view(t: &Tunnel) -> Value {
    let (up, down) = t.bytes();
    json!({
        "id": t.id,
        "status": "open",
        "user_id": t.user_id,
        "user": t.user,
        "server_id": t.server_id,
        "server": t.server,
        "target": target_json(&t.target),
        "port": t.port,
        "role": t.target.role,
        "dial_ip": t.target.dial_ip,
        "bind": t.bind,
        "direct": t.direct,
        "grant_id": t.target.grant_id,
        "started_at": t.started_at,
        "opened_at": t.started_at,
        "expires_at": expiry_json(t.expires_at),
        "never_expires": t.expires_at >= NEVER_EXPIRES,
        "connections": t.connections,
        "bytes_up": up,
        "bytes_down": down,
    })
}

pub(crate) fn row_view(r: &TunnelRecord, user: &str, server: &str) -> Value {
    let service =
        (r.target_kind == TunnelTargetKind::Stack).then(|| r.target_ref.rsplit('/').next().unwrap_or_default());
    json!({
        "id": r.id,
        "status": if r.closed_at.is_some() { "closed" } else { "open" },
        "user_id": r.user_id,
        "user": user,
        "server_id": r.server_id,
        "server": server,
        "target": { "kind": r.target_kind, "ref": r.target_ref, "name": r.label, "label": r.label, "service": service },
        "port": r.port,
        "dial_ip": r.dial_ip,
        "bind": r.bind,
        "grant_id": r.grant_id,
        "started_at": r.opened_at,
        "opened_at": r.opened_at,
        "expires_at": expiry_json(r.expires_at),
        "never_expires": r.never_expires(),
        "closed_at": r.closed_at,
        "close_reason": r.close_reason,
        "connections": 0,
        "bytes_up": r.bytes_up,
        "bytes_down": r.bytes_down,
    })
}

pub(crate) fn record(t: &Tunnel) -> TunnelRecord {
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

/// Ends a tunnel everywhere: the registry (every leg closes) and its row.
pub async fn end_tunnel(state: &Remote, id: &str, reason: &'static str) -> Option<Tunnel> {
    let t = state.tunnels.close_with(id, reason)?;
    let (up, down) = t.bytes();
    if let Err(e) = state.store.close_tunnel(id, state.clock.now(), reason, up, down).await {
        tracing::warn!(error = %e, tunnel = id, "tunnel row not closed");
    }

    Some(t)
}
