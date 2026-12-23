//! The automatic update setting (`GET|PUT /agents/auto-update`); the loop
//! is [`forge_nodes::agent_updates::AgentUpdates::run`].

use axum::Json;
use axum::extract::State;
use forge_core::{Action, EntityKind, EntityRef};
use forge_nodes::agent_updates::{AUTO_MFA_MAX_AGE_MS, AutoUpdate, AutoUpdateChange};
use forge_nodes::packages::RunAs;
use serde_json::{Value, json};

use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

fn auto_view(a: &AutoUpdate) -> Value {
    json!({
        "enabled": a.enabled, "days": a.days, "start": a.start, "end": a.end, "batch": a.batch,
        "enabled_by": a.enabled_by.as_ref().map(|b| b.principal.to_string()),
        "enabled_at": a.enabled_by.as_ref().map(|b| b.at.0),
        "expires_at": a.enabled_by.as_ref().map(|b| b.at.0.saturating_add(AUTO_MFA_MAX_AGE_MS)),
        "last_target": a.last_target, "last_job": a.last_job, "last_error": a.last_error,
        "timezone": "UTC",
    })
}

/// `GET /agents/auto-update`.
pub async fn auto_get(
    State(state): State<NodesState>,
    caller: Caller,
    crate::auth::Ws(ws): crate::auth::Ws,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::new(EntityKind::Workspace, ws)).await?;
    Ok(Json(auto_view(&state.agent_updates.load_auto().await?)))
}

/// `PUT /agents/auto-update`: `system.update` on the platform (the setting
/// covers every node), and an MFA-verified session. Rollouts then run as
/// this person for at most [`AUTO_MFA_MAX_AGE_MS`]; saving again renews it.
pub async fn auto_put(
    State(state): State<NodesState>,
    caller: Caller,
    Json(req): Json<forge_api_types::agent_update::AutoUpdateInput>,
) -> ApiResult<Json<Value>> {
    let platform = EntityRef::platform();

    if state.sign_in.mfa_policy.required() && !caller.ctx().mfa {
        caller.audit_denied(forge_core::audit_actions::AGENT_AUTO_UPDATE_UPDATE, &platform, None, "MFA required").await;
        return Err(ApiError::step_up_required("changing automatic agent updates needs an MFA-verified session"));
    }

    caller.authorize(Action::SystemUpdate, platform.clone()).await?;
    let change =
        AutoUpdateChange { enabled: req.enabled, days: req.days, start: req.start, end: req.end, batch: req.batch };
    let who = RunAs { principal: caller.principal(), context: caller.ctx() };
    let a = state.agent_updates.put_auto(change, who).await?;
    caller
        .audit(
            forge_core::audit_actions::AGENT_AUTO_UPDATE_UPDATE,
            &platform,
            None,
            json!({ "enabled": a.enabled, "days": a.days, "start": a.start, "end": a.end, "batch": a.batch }),
        )
        .await;

    Ok(Json(auto_view(&a)))
}
