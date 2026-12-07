//! Temporary SFTP access.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::ServerId;
use forge_core::files::FileGrant;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// Where clients connect: configured host and port, or the API's host and
/// the listener's port.
pub(crate) fn sftp_endpoint(state: &FilesState) -> (String, u16) {
    use std::net::SocketAddr;
    let cfg = &state.config.sftp;
    let host = cfg.public_host.clone().unwrap_or_else(|| {
        let url = state.public_address.get();
        let url = url.as_str();
        let rest = url.split_once("://").map_or(url, |(_, r)| r);
        let host = rest.split(['/', '?']).next().unwrap_or("localhost");

        // Strip a port, keeping IPv6 brackets.
        match host.rsplit_once(':') {
            Some((h, p)) if p.bytes().all(|b| b.is_ascii_digit()) && !h.ends_with(':') => h.to_owned(),
            _ => host.to_owned(),
        }
    });
    let bound = state.sftp_bound.get().map_or(cfg.listen.port(), SocketAddr::port);

    (host, cfg.public_port.unwrap_or(bound))
}

/// Connection details clients need (no secrets).
pub async fn sftp_info(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<Value>> {
    // Same visibility as the explorer itself.
    state.files.roots(&actor(&caller), id).await.map_err(api_error)?;

    let Some(key) = state.sftp_host_key.as_ref() else {
        return Ok(Json(json!({ "enabled": false })));
    };

    let (host, port) = sftp_endpoint(&state);

    Ok(Json(json!({
        "enabled": true,
        "protocol": "SFTP",
        "host": host,
        "port": port,
        "fingerprint": key.fingerprint(),
        "max_hours": state.config.sftp.max_hours,
        "allow_never_expiry": state.files.allow_never_expiry(),
        "can_never_expire": state.files.can_issue_never_expiring(&actor(&caller), id).await,
    })))
}

/// A grant as the API shows it: plus `status`, `active` and `never_expires`.
pub(crate) fn grant_json(g: &FileGrant, now: forge_core::Timestamp) -> Value {
    let mut v = json!(g);
    v["active"] = json!(g.is_active(now));
    v["status"] = json!(g.status(now));
    v["never_expires"] = json!(g.never_expires());

    v
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct GrantFilter {
    /// Only grants on this server.
    pub server: Option<String>,
    /// `active`, `expired` or `revoked`.
    pub status: Option<String>,
    /// Case-insensitive match on the name, id, creator or server name.
    pub q: Option<String>,
}

/// Temporary SFTP access grants across the fleet: on every server where
/// you hold `file.read`, all grants with `file.admin`, else your own.
pub async fn list_all_grants(
    State(state): State<FilesState>,
    caller: Caller,
    Query(f): Query<GrantFilter>,
) -> ApiResult<Json<Value>> {
    if let Some(s) = f.status.as_deref()
        && !matches!(s, "active" | "expired" | "revoked")
    {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            crate::error_codes::INVALID,
            "status is active, expired or revoked",
        ));
    }

    let now = state.clock.now();
    let q = f.q.as_deref().map(str::to_lowercase).filter(|q| !q.is_empty());
    let grants: Vec<Value> = state
        .files
        .list_all_grants(&actor(&caller))
        .await
        .map_err(api_error)?
        .into_iter()
        .filter(|(g, _)| f.server.as_deref().is_none_or(|s| s == g.server_id.to_string()))
        .filter(|(g, _)| f.status.as_deref().is_none_or(|s| s == g.status(now)))
        .filter(|(g, s)| {
            q.as_deref().is_none_or(|q| {
                let name = s.display_name.as_deref().unwrap_or(&s.hostname);
                [g.name.as_str(), g.id.as_str(), g.created_by.as_str(), name, s.hostname.as_str()]
                    .iter()
                    .any(|f| f.to_lowercase().contains(q))
            })
        })
        .map(|(g, s)| {
            let mut v = grant_json(&g, now);
            v["server_name"] = json!(s.display_name.as_deref().unwrap_or(&s.hostname));
            v
        })
        .collect();

    Ok(Json(json!({ "grants": grants })))
}

/// One temporary SFTP access grant (no secrets).
pub async fn get_grant(
    State(state): State<FilesState>,
    caller: Caller,
    Path((id, grant)): Path<(ServerId, String)>,
) -> ApiResult<Json<Value>> {
    let g = state.files.get_grant(&actor(&caller), id, &grant).await.map_err(api_error)?;
    Ok(Json(grant_json(&g, state.clock.now())))
}

/// Changes a grant (folders, permissions, restrictions, name, expiry)
/// without changing its password. Needs a recent MFA check.
pub async fn update_grant(
    State(state): State<FilesState>,
    caller: Caller,
    Path((id, grant)): Path<(ServerId, String)>,
    Json(req): Json<forge_files::GrantChanges>,
) -> ApiResult<Json<Value>> {
    let g = state.files.update_grant(&actor(&caller), id, &grant, req).await.map_err(api_error)?;
    Ok(Json(grant_json(&g, state.clock.now())))
}

/// Replaces a grant's password; the new one is in this answer only.
pub async fn reset_grant_password(
    State(state): State<FilesState>,
    caller: Caller,
    Path((id, grant)): Path<(ServerId, String)>,
) -> ApiResult<Json<Value>> {
    let Some(key) = state.sftp_host_key.as_ref() else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            crate::error_codes::SFTP_DISABLED,
            "the SFTP gateway is not enabled on this Forge",
        ));
    };

    let issued = state.files.reset_grant_password(&actor(&caller), id, &grant).await.map_err(api_error)?;
    let (host, port) = sftp_endpoint(&state);

    Ok(Json(json!({
        "grant": grant_json(&issued.grant, state.clock.now()),
        "connection": {
            "protocol": "SFTP",
            "host": host,
            "port": port,
            "username": issued.grant.id,
            "password": issued.token,
            "expires_at": issued.grant.expires_at.0,
            "fingerprint": key.fingerprint(),
        },
    })))
}

/// Temporary SFTP access grants on a server (all with `file.admin`, else your own).
pub async fn list_grants(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
) -> ApiResult<Json<Value>> {
    let grants = state.files.list_grants(&actor(&caller), id).await.map_err(api_error)?;
    let now = state.clock.now();
    let grants: Vec<Value> = grants.into_iter().map(|g| grant_json(&g, now)).collect();

    Ok(Json(json!({ "grants": grants })))
}

/// Issues temporary SFTP access; the token is in this answer only.
pub async fn create_grant(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(req): Json<forge_files::NewGrant>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let Some(key) = state.sftp_host_key.as_ref() else {
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            crate::error_codes::SFTP_DISABLED,
            "the SFTP gateway is not enabled on this Forge",
        ));
    };

    let issued = state.files.create_grant(&actor(&caller), id, req).await.map_err(api_error)?;
    let (host, port) = sftp_endpoint(&state);

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "grant": grant_json(&issued.grant, state.clock.now()),
            "connection": {
                "protocol": "SFTP",
                "host": host,
                "port": port,
                "username": issued.grant.id,
                "password": issued.token,
                "expires_at": issued.grant.expires_at.0,
                "fingerprint": key.fingerprint(),
            },
        })),
    ))
}

/// Revokes a temporary SFTP access grant; open sessions close.
pub async fn revoke_grant(
    State(state): State<FilesState>,
    caller: Caller,
    Path((id, grant)): Path<(ServerId, String)>,
) -> ApiResult<Json<Value>> {
    let g = state.files.revoke_grant(&actor(&caller), id, &grant).await.map_err(api_error)?;
    Ok(Json(grant_json(&g, state.clock.now())))
}
