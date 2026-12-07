//! Watching an image tag for new releases.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::{Action, ServiceId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// Body of `PUT /services/{id}/watch`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct WatchInput {
    /// Minutes between registry checks, 5 to 1440.
    pub interval_minutes: u32,
    /// Redeploy only inside this daily window, `HH:MM-HH:MM` UTC.
    #[serde(default)]
    pub window: Option<String>,
}

/// `GET /services/{id}/watch`: the service's watched tag, or `null`.
pub async fn get_watch(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<Json<Option<crate::tag_watch::Watch>>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::View, svc_ref(app.id)).await?;

    Ok(Json(crate::tag_watch::get(&state.store, id).await?))
}

/// `PUT /services/{id}/watch`: follow the image's tag (issue #94). The
/// server checks the registry every `interval_minutes` and redeploys when
/// the digest changes, as the caller (`deploy` on the service).
pub async fn set_watch(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(input): Json<WatchInput>,
) -> ApiResult<Json<crate::tag_watch::Watch>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;

    let image = app.spec.get("image").and_then(Value::as_str).unwrap_or_default();
    let known = state.registries.for_image(app.workspace_id, image).await?.is_some();
    crate::tag_watch::check(&app, input.interval_minutes, known).map_err(ApiError::bad_request)?;
    let window =
        input.window.as_deref().map(crate::tag_watch::Window::parse).transpose().map_err(ApiError::bad_request)?;

    // A changed setting keeps the digest seen so far: no deploy for it.
    let previous = crate::tag_watch::get(&state.store, id).await?;
    let w = crate::tag_watch::Watch {
        interval_minutes: input.interval_minutes,
        window,
        by: caller.principal(),
        digest: previous.as_ref().and_then(|p| p.digest.clone()),
        checked_at: None,
        last_error: None,
        pending: false,
        deployed_digest: previous.as_ref().and_then(|p| p.deployed_digest.clone()),
        triggered: previous.as_ref().and_then(|p| p.triggered.clone()),
        result: None,
        failures: 0,
        triggered_jobs: Vec::new(),
        deploy_failures: 0,
    };
    crate::tag_watch::put(&state.store, id, &w, state.clock.now()).await?;
    caller
        .audit(
            crate::tag_watch::AUDIT_SET,
            &svc_ref(app.id),
            Some(app.workspace_id),
            json!({ "service": app.name, "image": image, "interval_minutes": w.interval_minutes, "window": input.window }),
        )
        .await;

    Ok(Json(w))
}

/// `DELETE /services/{id}/watch`: stop following the tag.
pub async fn delete_watch(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<StatusCode> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;
    crate::tag_watch::remove(&state.store, id).await?;
    caller
        .audit(crate::tag_watch::AUDIT_OFF, &svc_ref(app.id), Some(app.workspace_id), json!({ "service": app.name }))
        .await;

    Ok(StatusCode::NO_CONTENT)
}
