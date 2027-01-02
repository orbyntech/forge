//! The ingest keys of a service.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::logs::LogKey;
use forge_core::{Action, EntityKind, EntityRef, LogKeyId, Principal, ServiceId};
use forge_telemetry::logs::{AUDIT_KEY_CREATE, AUDIT_KEY_REVEAL, AUDIT_KEY_REVOKE, CreatedKey};
use serde::Serialize;
use serde_json::json;

use super::{app_ref, logs_error};
use crate::api::areas::TelemetryState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// `GET /api/v1/services/{id}/log-keys`
pub async fn list_keys(
    State(state): State<TelemetryState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<Json<Vec<LogKey>>> {
    caller.authorize(Action::LogManage, app_ref(id)).await?;
    Ok(Json(state.logs.list_keys(id).await.map_err(logs_error)?))
}

/// `POST /api/v1/services/{id}/log-keys`: the token is in this response only.
pub async fn create_key(
    State(state): State<TelemetryState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(body): Json<forge_api_types::log::NewLogKey>,
) -> ApiResult<(StatusCode, Json<CreatedKey>)> {
    caller.authorize(Action::LogManage, app_ref(id)).await?;
    let app = state.logs.services(Some(id)).await.map_err(logs_error)?.into_iter().next();
    let app = app.ok_or_else(|| ApiError::not_found("service not found"))?;
    let Principal::User(user) = caller.principal();
    let created = state.logs.create_key(id, &body.name, Some(user)).await.map_err(logs_error)?;
    state.analytics_maps.nudge();
    caller
        .audit(
            AUDIT_KEY_CREATE,
            &app_ref(id),
            Some(app.workspace_id),
            json!({ "service": app.name, "key_id": created.key.id, "name": created.key.name, "prefix": created.key.prefix }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(created)))
}

/// `DELETE /api/v1/log-keys/{id}`
pub async fn revoke_key(
    State(state): State<TelemetryState>,
    caller: Caller,
    Path(id): Path<LogKeyId>,
) -> ApiResult<StatusCode> {
    let key = state.logs.get_key(id).await.map_err(logs_error)?.ok_or_else(|| ApiError::not_found("no such key"))?;
    caller.authorize(Action::LogManage, app_ref(key.service_id)).await?;
    let workspace =
        state.logs.services(Some(key.service_id)).await.map_err(logs_error)?.first().map(|a| a.workspace_id);
    state.logs.revoke_key(id).await.map_err(logs_error)?;
    state.analytics_maps.nudge();
    caller
        .audit(
            AUDIT_KEY_REVOKE,
            &app_ref(key.service_id),
            workspace,
            json!({ "key_id": key.id, "name": key.name, "prefix": key.prefix }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

/// A revealed ingest key.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct RevealedKey {
    #[schemars(with = "String")]
    pub id: LogKeyId,
    pub token: String,
}

/// `POST /api/v1/log-keys/{id}/reveal`: the key's token (D-185). Needs
/// `secret.read` on the service's environment (platform and workspace
/// admins, fresh MFA); refused with an API key. Audited, never the token.
/// Keys made before tokens were sealed answer 409: replace them instead.
pub async fn reveal_key(
    State(state): State<TelemetryState>,
    caller: Caller,
    Path(id): Path<LogKeyId>,
) -> ApiResult<Json<RevealedKey>> {
    let key = state.logs.get_key(id).await.map_err(logs_error)?.ok_or_else(|| ApiError::not_found("no such key"))?;
    let app = state.logs.services(Some(key.service_id)).await.map_err(logs_error)?.into_iter().next();
    let app = app.ok_or_else(|| ApiError::not_found("service not found"))?;
    let target = EntityRef::new(EntityKind::Environment, app.environment_id);

    if caller.via_api_key() {
        let why = "ingest keys cannot be revealed with an API key";
        caller.audit_denied(AUDIT_KEY_REVEAL, &target, Some(app.workspace_id), why).await;

        return Err(ApiError::forbidden(why));
    }

    caller.authorize(Action::SecretRead, target.clone()).await?;

    let Some(token) = state.logs.reveal_key(id).await.map_err(logs_error)? else {
        return Err(ApiError::conflict("this key was made before keys were kept sealed; create a new one instead"));
    };

    caller
        .audit(
            AUDIT_KEY_REVEAL,
            &target,
            Some(app.workspace_id),
            json!({ "service": app.name, "key_id": key.id, "name": key.name, "prefix": key.prefix }),
        )
        .await;

    Ok(Json(RevealedKey { id, token }))
}
