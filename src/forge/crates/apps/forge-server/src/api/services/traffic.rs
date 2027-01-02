//! Whether unhealthy copies of a service leave its endpoints (D-330).

use axum::Json;
use axum::extract::{Path, State};
use forge_core::audit_actions::SERVICE_TRAFFIC;
use forge_core::service_traffic::HeldCopy;
use forge_core::{Action, ServiceId};
use serde::Serialize;

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// The setting as `GET /services/{id}` shows it.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct TrafficView {
    pub take_out_unhealthy: bool,
    /// The copies that get no requests now.
    #[schemars(with = "Vec<serde_json::Value>")]
    pub taken_out: Vec<HeldCopy>,
}

/// What the audit entry holds.
#[derive(Debug, Serialize)]
struct Changed<'a> {
    service: &'a str,
    take_out_unhealthy: bool,
}

pub(super) async fn view(state: &WorkloadsState, id: ServiceId) -> ApiResult<TrafficView> {
    let stored = state.unhealthy.traffic.service_traffic(id).await?;

    Ok(TrafficView { take_out_unhealthy: stored.take_out_unhealthy, taken_out: stored.held })
}

/// `PUT /services/{id}/traffic`: turns it on or off.
pub async fn set_traffic(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(input): Json<forge_api_types::service::TrafficInput>,
) -> ApiResult<Json<TrafficView>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;

    if input.take_out_unhealthy && state.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
        return Err(ApiError::conflict("Docker Swarm already sends requests only to healthy tasks of this service"));
    }

    state.unhealthy.traffic.set_take_out_unhealthy(id, input.take_out_unhealthy).await?;
    let details = serde_json::to_value(Changed { service: &app.name, take_out_unhealthy: input.take_out_unhealthy })
        .map_err(forge_core::DomainError::internal)?;
    caller.audit(SERVICE_TRAFFIC, &svc_ref(app.id), Some(app.workspace_id), details).await;

    Ok(Json(view(&state, id).await?))
}
