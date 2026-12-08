//! Uploaded TLS certificates for ingress endpoints (paid / company CAs).
//!
//! * `GET    /api/v1/certificates` — metadata only (`workspace view`)
//! * `POST   /api/v1/certificates` — `{name, chain_pem, key_pem}`; validated,
//!   key sealed (`workspace.manage`)
//! * `DELETE /api/v1/certificates/{id}` — refused while an endpoint uses it
//!
//! The private key is never returned: it is sealed at upload and unsealed
//! only when the `agent.command` job sends an endpoint to its edge nodes.
//! Expiry is shown everywhere a certificate is listed.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::model::TlsCertificate;
use forge_core::ports::{CertificateRepository, SiteRepository};
use forge_core::{Action, CertificateId, DomainError, EntityRef, Timestamp, WorkspaceId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{IngressArea, IngressState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};
use crate::jobs::agent_command::certificate_aad;
pub use forge_ingress::certificates::{covers, parse};

#[derive(Deserialize, schemars::JsonSchema)]
pub struct Upload {
    pub name: String,
    pub chain_pem: String,
    pub key_pem: String,
}

impl std::fmt::Debug for Upload {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Upload").field("name", &self.name).field("key_pem", &"<redacted>").finish()
    }
}

fn view(c: &TlsCertificate, used_by: &[String], now: Timestamp) -> Value {
    json!({
        "id": c.id,
        "name": c.name,
        "domains": c.domains,
        "issuer": c.issuer,
        "not_before": c.not_before,
        "not_after": c.not_after,
        "days_left": (c.not_after.0 - now.0).div_euclid(86_400_000),
        "fingerprint": c.fingerprint,
        "used_by": used_by,
        "created_at": c.created_at,
        "updated_at": c.updated_at,
    })
}

/// Endpoint names using each certificate.
/// Per uploaded certificate, the endpoints that serve it: every endpoint
/// with `whole`, else only those the caller may view.
async fn usage(
    state: &IngressArea,
    caller: &Caller,
    whole: bool,
) -> ApiResult<std::collections::HashMap<String, Vec<String>>> {
    let mut out: std::collections::HashMap<String, Vec<String>> = std::collections::HashMap::new();
    let sites = state.store.list_sites().await?;
    let visible = if whole { vec![true; sites.len()] } else { super::sites::visible_sites(caller, &sites).await };

    for (s, _) in sites.into_iter().zip(visible).filter(|(_, ok)| *ok) {
        if s.config["spec"]["tls"] == "uploaded"
            && let Some(id) = s.config["spec"]["cert_id"].as_str()
        {
            out.entry(id.to_owned()).or_default().push(s.name.clone());
        }
    }

    Ok(out)
}

pub async fn list(State(state): State<IngressState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<Vec<Value>>> {
    // `view` on the workspace shows every certificate. Any other member of
    // the workspace sees the certificates the endpoints they may view serve
    // (and only those endpoints in "used by"). Without any role here the
    // request is refused (and recorded).
    let whole = caller.can(Action::View, EntityRef::workspace(ws)).await;
    if !whole
        && !forge_identity::console_access::is_member(&state.store, &state.store, caller.session.user.id, ws).await?
    {
        caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    }

    let used = usage(&state, &caller, whole).await?;
    let now = state.clock.now();

    Ok(Json(
        state
            .store
            .list_certificates(Some(ws))
            .await?
            .iter()
            .filter(|c| whole || used.contains_key(&c.id.to_string()))
            .map(|c| view(c, used.get(&c.id.to_string()).map_or(&[], Vec::as_slice), now))
            .collect(),
    ))
}

/// Loads a certificate of this workspace (for endpoint validation).
pub async fn load(state: &IngressArea, ws: WorkspaceId, id: &str) -> ApiResult<TlsCertificate> {
    let id: CertificateId = id.parse().map_err(|_| ApiError::bad_request("invalid certificate id"))?;
    match state.store.get_certificate(id).await? {
        Some(c) if c.workspace_id == ws => Ok(c),
        _ => Err(ApiError::bad_request("certificate not found")),
    }
}

pub async fn create(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<Upload>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    caller.authorize(Action::WorkspaceManage, EntityRef::workspace(ws)).await?;
    let name = req.name.trim().to_owned();
    if name.is_empty() || name.len() > 100 {
        return Err(ApiError::bad_request("name: 1 to 100 characters"));
    }

    let now = state.clock.now();
    let p = parse(&req.chain_pem, &req.key_pem, now.0).map_err(ApiError::bad_request)?;
    let id = CertificateId::new();
    let sealed_key =
        state.envelope.seal(req.key_pem.as_bytes(), &certificate_aad(id)).map_err(DomainError::internal)?;
    let cert = TlsCertificate {
        id,
        workspace_id: ws,
        name,
        domains: p.domains,
        issuer: p.issuer,
        not_before: Timestamp(p.not_before),
        not_after: Timestamp(p.not_after),
        fingerprint: p.fingerprint,
        chain_pem: p.chain_pem,
        sealed_key,
        created_by: caller.principal(),
        created_at: now,
        updated_at: now,
    };
    state.store.put_certificate(&cert).await?;
    caller
        .audit(
            forge_core::audit_actions::CERTIFICATE_UPLOAD,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({ "certificate": id, "name": cert.name, "domains": cert.domains, "not_after": cert.not_after, "fingerprint": cert.fingerprint }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(view(&cert, &[], now))))
}

pub async fn delete(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::WorkspaceManage, EntityRef::workspace(ws)).await?;
    let cert = load(&state, ws, &id).await.map_err(|_| ApiError::not_found("certificate not found"))?;
    if let Some(users) = usage(&state, &caller, true).await?.get(&cert.id.to_string()) {
        return Err(ApiError::conflict(format!("used by {}; switch those endpoints first", users.join(", "))));
    }

    state.store.delete_certificate(cert.id).await?;
    caller
        .audit(
            forge_core::audit_actions::CERTIFICATE_DELETE,
            &EntityRef::workspace(ws),
            Some(ws),
            json!({ "certificate": cert.id, "name": cert.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
