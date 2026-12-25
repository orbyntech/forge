//! Actions on one instance of a service. A `deploy` is recorded in the
//! deployments feed as a manual deploy run (D-286).

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use forge_core::deploy_feed::{DeploySource, DeployTarget};
use forge_core::model::JobStatus;
use forge_core::ports::{JobRepository, ServiceRepository};
use forge_core::{Action, ServerId, ServiceId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use forge_deploy_log::DeployRequest;

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ActionInput {
    pub action: String,
    #[serde(default)]
    pub tail: u32,
    /// `follow`: the cursor returned by the previous segment.
    #[serde(default)]
    pub cursor: String,
}

pub async fn action(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path((id, server)): Path<(ServiceId, ServerId)>,
    Json(req): Json<ActionInput>,
) -> ApiResult<Json<Value>> {
    if !forge_catalog::apps::APP_ACTIONS.contains(&req.action.as_str()) {
        return Err(ApiError::bad_request("unknown action"));
    }

    let app = load_own(&state, id).await?;
    let needed =
        if matches!(req.action.as_str(), "status" | "logs" | "follow") { Action::View } else { Action::Deploy };

    if req.cursor.len() > 512 || req.cursor.contains(['\n', '\0']) {
        return Err(ApiError::bad_request("invalid cursor"));
    }

    caller.authorize(needed, svc_ref(app.id)).await?;

    if matches!(req.action.as_str(), "deploy" | "prepare") && crate::jobs::app::adopted_unit(&app).is_some() {
        return Err(ApiError::conflict(crate::jobs::app::ADOPTED_UNIT_NO_DEPLOY));
    }

    if matches!(req.action.as_str(), "deploy" | "remove") {
        state.deploy.refuse_during_rollout(app.id).await?;
    }

    // Never in place behind the strategy's back.
    if req.action == "deploy" && state.deploy.follows_strategy(&app).await? {
        return Err(ApiError::conflict(
            "this service deploys with its release strategy, on all its nodes: use POST /services/{id}/deploy",
        ));
    }

    if !state.store.list_instances(id).await?.iter().any(|i| i.server_id == server) {
        return Err(ApiError::not_found("the service is not placed on this node"));
    }

    let mounts =
        if req.action == "deploy" { privileged_mounts(&state, &caller, &app, server).await? } else { Vec::new() };
    let job = submit(
        &state,
        &caller,
        Submit {
            app: &app,
            server,
            action: &req.action,
            tail: req.tail.clamp(0, 5000),
            cursor: &req.cursor,
            privileged_mounts: &mounts,
        },
    )
    .await?;

    if req.action == "deploy" {
        let run = DeployRequest {
            workspace: app.workspace_id,
            target: DeployTarget::Service(app.id),
            source: DeploySource::Manual,
            jobs: vec![job.id],
            by: caller.principal(),
        };
        state.deploy_log.note(run).await;
    }

    if needed == Action::Deploy {
        caller
            .audit(
                &format!("service.{}", req.action),
                &ns_ref(app.environment_id),
                Some(app.workspace_id),
                json!({ "service": app.name, "server_id": server, "job_id": job.id, "privileged_mounts": mounts }),
            )
            .await;
    }

    // Quick actions answer inline; deploys and job runs are followed via Jobs.
    // `follow` segments stream through `GET /jobs/{id}/live`.
    let wait =
        if matches!(req.action.as_str(), "deploy" | "follow") { Duration::ZERO } else { Duration::from_secs(25) };
    let deadline = tokio::time::Instant::now() + wait;

    loop {
        let j = state.store.get_job(job.id).await?;
        match j.status {
            JobStatus::Succeeded => {
                return Ok(Json(json!({ "job_id": j.id, "status": "succeeded", "result": j.state.get("output") })));
            }
            JobStatus::Failed | JobStatus::Cancelled => {
                return Ok(Json(json!({ "job_id": j.id, "status": "failed", "error": j.last_error })));
            }
            _ if tokio::time::Instant::now() >= deadline => {
                return Ok(Json(json!({ "job_id": j.id, "status": "running" })));
            }
            _ => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}
