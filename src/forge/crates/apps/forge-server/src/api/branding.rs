//! The console's branding (D-299), shown under **Settings → Branding**.
//!
//! * `GET /api/v1/branding` — the name, tagline, titles and logo in effect.
//!   Public: the sign-in page shows them.
//! * `GET /api/v1/branding/logo` — the uploaded logo. Public.
//! * `PUT /api/v1/server/branding` — changes them.
//! * `DELETE /api/v1/server/branding` — back to Forge's own.
//!
//! The writes need `system.update` on the platform and an MFA-verified
//! session, like the other server settings.

use axum::Json;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use forge_identity::branding::{AUDIT_RESET, AUDIT_UPDATE, BrandingError, BrandingInput, BrandingView};
use serde::Serialize;

use crate::api::areas::AdminState;
use crate::api::server_settings::guard;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// `PUT /server/branding` (declared here so the OpenAPI document types it).
#[derive(Debug, serde::Deserialize, schemars::JsonSchema)]
#[serde(transparent)]
pub struct BrandingRequest(pub BrandingInput);

/// What the audit log keeps: the texts, and the logo by its id only.
#[derive(Debug, Serialize)]
struct Change {
    from: BrandingView,
    to: BrandingView,
}

fn refused(e: BrandingError) -> ApiError {
    match e {
        BrandingError::Store(e) => e.into(),
        e => ApiError::bad_request(e.to_string()),
    }
}

pub async fn get(State(state): State<AdminState>) -> Json<BrandingView> {
    Json(state.branding.view())
}

/// The logo is someone's upload on this origin: an SVG opened by itself may
/// run nothing and load nothing. Its URL carries the logo's id (`?v=`), so a
/// browser may keep it for a day.
pub async fn logo(State(state): State<AdminState>) -> Response {
    let Some(logo) = state.branding.logo() else { return StatusCode::NOT_FOUND.into_response() };
    let headers = [
        (header::CONTENT_TYPE, HeaderValue::from_static(logo.mime)),
        (header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=86400")),
        (
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static("sandbox; default-src 'none'; style-src 'unsafe-inline'"),
        ),
    ];

    (headers, logo.bytes).into_response()
}

pub async fn put(
    State(state): State<AdminState>,
    caller: Caller,
    Json(BrandingRequest(req)): Json<BrandingRequest>,
) -> ApiResult<Json<BrandingView>> {
    let platform = guard(&caller, AUDIT_UPDATE).await?;
    let from = state.branding.view();

    let to = match state.branding.set(&req, state.clock.now()).await {
        Ok(v) => v,
        Err(e) => {
            caller.audit_failed(AUDIT_UPDATE, &platform, None, serde_json::Value::Null, &e.to_string()).await;
            return Err(refused(e));
        }
    };

    caller.audit(AUDIT_UPDATE, &platform, None, details(from, &to)?).await;

    Ok(Json(to))
}

pub async fn delete(State(state): State<AdminState>, caller: Caller) -> ApiResult<Json<BrandingView>> {
    let platform = guard(&caller, AUDIT_RESET).await?;
    let from = state.branding.view();
    let to = state.branding.reset(state.clock.now()).await.map_err(refused)?;
    caller.audit(AUDIT_RESET, &platform, None, details(from, &to)?).await;

    Ok(Json(to))
}

fn details(from: BrandingView, to: &BrandingView) -> ApiResult<serde_json::Value> {
    Ok(serde_json::to_value(Change { from, to: to.clone() }).map_err(forge_core::DomainError::internal)?)
}
