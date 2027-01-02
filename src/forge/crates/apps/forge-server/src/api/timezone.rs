//! The time zone emails show times in (D-304), shown under **Settings**.
//!
//! * `PUT /api/v1/server/timezone` — sets it.
//! * `DELETE /api/v1/server/timezone` — back to UTC.
//!
//! `GET /api/v1/server/settings` has the one in effect. Both writes need
//! `system.update` on the platform and an MFA-verified session, like the
//! other server settings.

use axum::Json;
use axum::extract::State;
use forge_identity::timezone::{AUDIT_CLEAR, AUDIT_UPDATE, TimezoneError, TimezoneView};
use serde::Serialize;

use crate::api::areas::AdminState;
use crate::api::server_settings::guard;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// Audit details of a change.
#[derive(Serialize)]
struct Change {
    from: String,
    to: String,
}

async fn change(state: &AdminState, caller: &Caller, action: &str, name: Option<&str>) -> ApiResult<TimezoneView> {
    let platform = guard(caller, action).await?;
    let now = state.clock.now();
    let from = state.timezone.view(now).name;

    let done = match name {
        Some(n) => state.timezone.set(n, now).await,
        None => state.timezone.clear(now).await,
    };

    let view = match done {
        Ok(v) => v,
        Err(e) => {
            caller.audit_failed(action, &platform, None, serde_json::Value::Null, &e.to_string()).await;

            return Err(match e {
                TimezoneError::Unknown => ApiError::bad_request(format!("name: {e}")),
                TimezoneError::Store(e) => e.into(),
            });
        }
    };

    let details = serde_json::to_value(Change { from, to: view.name.clone() });
    caller.audit(action, &platform, None, details.map_err(forge_core::DomainError::internal)?).await;

    Ok(view)
}

pub async fn put(
    State(state): State<AdminState>,
    caller: Caller,
    Json(req): Json<forge_api_types::server_setting::TimezoneRequest>,
) -> ApiResult<Json<TimezoneView>> {
    Ok(Json(change(&state, &caller, AUDIT_UPDATE, Some(&req.name)).await?))
}

pub async fn delete(State(state): State<AdminState>, caller: Caller) -> ApiResult<Json<TimezoneView>> {
    Ok(Json(change(&state, &caller, AUDIT_CLEAR, None).await?))
}
