//! Renewing an endpoint's Let's Encrypt certificates now. The renewal loop
//! and the check itself are `forge_ingress::sites` (`Sites::run_renewals`).
//!
//! * `POST /api/v1/sites/{id}/renew` — renew now on every edge (`proxy.manage`, MFA)

use axum::Json;
use axum::extract::{Path, State};
use forge_core::{Action, EntityKind, EntityRef, ServerId};
use serde_json::{Value, json};

use super::sites::actor;
use crate::api::areas::IngressState;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

/// Renew now on every edge, regardless of the days left.
pub async fn renew_now(
    State(state): State<IngressState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<String>,
) -> ApiResult<Json<Value>> {
    let mut site = super::sites::load_visible(&state, &caller, ws, &id).await?;
    if site.config["spec"]["tls"] != "acme" {
        return Err(ApiError::bad_request(
            "only Let's Encrypt certificates are renewed by Forge; upload a new certificate from your CA instead",
        ));
    }

    let edges = state.sites.current_edges(&site).await?;
    if edges.is_empty() {
        return Err(ApiError::bad_request("this endpoint has no edge nodes"));
    }

    for e in edges {
        caller.authorize(Action::ProxyManage, EntityRef::new(EntityKind::Server, e)).await?;
    }

    let failed = state.sites.check_certificates(&mut site, &actor(&caller), true).await;
    let certs: serde_json::Map<String, Value> = site
        .edge_status
        .as_object()
        .map(|m| {
            m.iter()
                .filter(|(k, _)| k.parse::<ServerId>().is_ok())
                .map(|(k, v)| (k.clone(), v["cert"].clone()))
                .collect()
        })
        .unwrap_or_default();

    Ok(Json(json!({ "ok": !failed, "certificates": certs })))
}
