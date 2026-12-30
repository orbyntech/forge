//! Placing a service on nodes.

use std::collections::HashSet;

use axum::Json;
use axum::extract::{Path, State};
use forge_core::model::{Service, ServiceInstance};
use forge_core::ports::{ServerRepository, ServiceRepository};
use forge_core::{Action, EntityKind, EntityRef, ServerId, ServiceId};
use serde::Deserialize;
use serde_json::json;

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::app::build_spec;

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct Placement {
    #[schemars(with = "String")]
    pub server_id: ServerId,
    #[serde(default = "active")]
    pub role: String,
}
pub(crate) fn active() -> String {
    "active".into()
}

pub async fn place(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(placements): Json<Vec<Placement>>,
) -> ApiResult<Json<Vec<ServiceInstance>>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, ns_ref(app.environment_id)).await?;
    let existing = state.store.list_instances(id).await?;
    let wanted: HashSet<ServerId> = placements.iter().map(|p| p.server_id).collect();
    let actor = caller.principal().to_string();

    // A drained node takes no new placements (D-177); checked before
    // anything changes.
    for p in placements.iter().filter(|p| !existing.iter().any(|i| i.server_id == p.server_id)) {
        let server = state.store.get_server(p.server_id).await.map_err(|_| ApiError::not_found("server not found"))?;

        if server.drained {
            return Err(ApiError::conflict("this node is drained: undrain it before placing services on it"));
        }
    }

    for i in &existing {
        if !wanted.contains(&i.server_id) {
            if i.status == forge_core::model::InstanceStatus::Pending {
                // A prepared (never deployed) placement: its automatic root goes.
                crate::app_roots::remove(&state.store, state.audit.as_ref(), &actor, &app, i.server_id).await?;
                state.store.delete_instance(id, i.server_id).await?;
            } else {
                return Err(ApiError::conflict("use Remove to take a deployed instance off its node"));
            }
        }
    }

    let mut new_nodes = Vec::new();

    for p in placements {
        let role: forge_core::model::InstanceRole =
            p.role.parse().map_err(|_| ApiError::bad_request("role must be active or standby"))?;

        caller.authorize(Action::ServerManage, EntityRef::new(EntityKind::Server, p.server_id)).await?;
        let server = state.store.get_server(p.server_id).await.map_err(|_| ApiError::not_found("server not found"))?;
        if !existing.iter().any(|i| i.server_id == p.server_id) && crate::app_roots::supported(&server) {
            new_nodes.push(p.server_id);
        }

        let mut inst = existing.iter().find(|i| i.server_id == p.server_id).cloned().unwrap_or(ServiceInstance {
            service_id: id,
            server_id: p.server_id,
            role,
            status: forge_core::model::InstanceStatus::Pending,
            state: None,
            observed_at: None,
            last_job_id: None,
            last_error: None,
            updated_at: state.clock.now(),
            desired: forge_core::model::InstanceDesired::Running,
            deployed_release: None,
            exit_code: None,
        });
        inst.role = role;
        state.store.put_instance(&inst).await?;
    }

    // F-03: a native app's account, folder and file root are provisioned as
    // soon as it is placed, so code can be uploaded before the first deploy.
    let mut prepare_jobs = Vec::new();

    if crate::app_roots::spec_for(&app).is_some() {
        for server in new_nodes {
            prepare_jobs.push(submit(&state, &caller, Submit::plain(&app, server, "prepare")).await?.id);
        }
    }

    caller
        .audit(
            forge_core::audit_actions::SERVICE_PLACE,
            &ns_ref(app.environment_id),
            Some(app.workspace_id),
            json!({ "service": app.name, "prepare_jobs": prepare_jobs }),
        )
        .await;

    Ok(Json(state.store.list_instances(id).await?))
}

/// Container volumes of `app` on `server` outside its own folder and the
/// node's approved file roots. When there are any, the caller needs
/// `stack.privileged` (administrators, MFA), the same rule as compose stacks;
/// the job re-authorizes it at every step and refuses mounts added later.
pub(crate) async fn privileged_mounts(
    state: &WorkloadsState,
    caller: &Caller,
    app: &Service,
    server: ServerId,
) -> ApiResult<Vec<String>> {
    let mounts = mounts_needing_approval(state, app, server).await?;
    authorize_privileged(caller, app, &mounts).await?;

    Ok(mounts)
}

/// The privileged settings of `app` on `server` (see [`privileged_mounts`]),
/// without authorizing them.
pub(crate) async fn mounts_needing_approval(
    state: &WorkloadsState,
    app: &Service,
    server: ServerId,
) -> ApiResult<Vec<String>> {
    let spec = build_spec(app, None).map_err(ApiError::bad_request)?;
    let roots = forge_core::stacks::bind_roots(&state.store, server).await;

    Ok(crate::jobs::app::privileged_mounts(&spec, &roots))
}

/// `stack.privileged` for `mounts` (none: nothing to check). A refusal names
/// the settings that made the deploy privileged (issue #83).
pub(crate) async fn authorize_privileged(caller: &Caller, app: &Service, mounts: &[String]) -> ApiResult<()> {
    if mounts.is_empty() {
        return Ok(());
    }

    caller.authorize(Action::StackPrivileged, ns_ref(app.environment_id)).await.map_err(|mut e| {
        e.message = format!(
            "{}; privileged settings of this service: {} (a host path outside its folder and the approved read-write directory roots, or an added capability, device or sysctl). A webhook or watched tag can deploy them only while the definition matches an MFA-approved deploy except for the image tag: deploy it once from a verified session",
            e.message,
            mounts.join(", ")
        );
        e
    })
}
