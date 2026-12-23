//! Changing an environment, promoting another environment's services into
//! it, and redeploying all of its services.
//!
//! * `PATCH /api/v1/environments/{id}`: name and `protected`
//!   (`workspace.manage`; turning `protected` off also needs an
//!   MFA-verified session).
//! * `POST /api/v1/environments/{id}/promote`: the source environment's
//!   services file ([`crate::service_files`], D-178) planned against this
//!   environment and, unless `dry_run`, applied (`view` on the source,
//!   `deploy` here, plus what applying the plan needs).
//! * `POST /api/v1/environments/{id}/redeploy`: every service deployed on
//!   its nodes again, each as `POST /services/{id}/deploy` would.

use std::collections::BTreeMap;

use axum::Json;
use axum::extract::{Path, State};
use forge_api_types::environment::{Redeployed, SkippedService};
use forge_core::audit_actions::{ENVIRONMENT_PROMOTE, ENVIRONMENT_REDEPLOY, ENVIRONMENT_UPDATE};
use forge_core::deploy_feed::DeploySource;
use forge_core::model::Environment;
use forge_core::{Action, EntityKind, EntityRef, EnvironmentId, JobId};
use forge_nodes::environments::{EnvironmentEdit, EnvironmentServices};
use serde::Serialize;
use serde_json::Value;

use super::tenancy::{name_taken, valid_tenancy_name};
use crate::api::areas::{TenancyState, WorkloadsState};
use crate::api::audit_value::audit_value;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::service_files::{Applier, FileRequest, REMOVING_SOURCE, ServicesPlan, counts};

fn env_ref(id: EnvironmentId) -> EntityRef {
    EntityRef::new(EntityKind::Environment, id)
}

/// Audit details of a promotion.
#[derive(Serialize)]
struct PromoteDetails<'a> {
    from: EnvironmentId,
    from_name: &'a str,
    dry_run: bool,
    prune: bool,
    /// Planned changes by kind.
    changes: BTreeMap<String, usize>,
    /// The jobs an apply started; absent for a dry run.
    #[serde(skip_serializing_if = "Option::is_none")]
    jobs: Option<&'a [JobId]>,
}

/// Audit details of a redeploy.
#[derive(Serialize)]
struct RedeployDetails<'a> {
    services: usize,
    jobs: &'a [JobId],
    skipped: usize,
}

/// `PATCH /environments/{id}`: changes the fields given.
pub async fn update(
    State(state): State<TenancyState>,
    caller: Caller,
    Path(id): Path<EnvironmentId>,
    Json(req): Json<forge_api_types::environment::UpdateEnvironment>,
) -> ApiResult<Json<Environment>> {
    let target = env_ref(id);
    caller.authorize(Action::WorkspaceManage, target.clone()).await?;
    let e = state.environments.get(id).await?;

    // Lifting the protection is the risky direction: step-up first.
    if req.protected == Some(false) && e.protected {
        caller.require_mfa(ENVIRONMENT_UPDATE, &target).await?;
    }

    let name = req.name.as_deref().map(valid_tenancy_name).transpose()?;
    let edit = EnvironmentEdit { name, protected: req.protected };
    let ws = e.workspace_id;

    let (e, changes) = match state.environments.update(e, edit).await {
        Ok(done) => done,
        Err(f) => {
            // A rename saved before the failure is recorded as done; the
            // whole request as failed.
            if !f.applied.is_empty() {
                caller.audit(ENVIRONMENT_UPDATE, &target, Some(ws), audit_value(&f.applied)).await;
            }

            caller.audit_failed(ENVIRONMENT_UPDATE, &target, Some(ws), Value::Null, &f.error.to_string()).await;

            return Err(name_taken(f.error));
        }
    };

    if !changes.is_empty() {
        caller.audit(ENVIRONMENT_UPDATE, &target, Some(e.workspace_id), audit_value(&changes)).await;
    }

    Ok(Json(e))
}

/// The answer of a promotion: the plan, and the jobs an apply started.
#[derive(Debug, Serialize)]
pub struct Promotion {
    pub plan: ServicesPlan,
    /// The first job started (absent for a dry run or when nothing changed).
    pub job_id: Option<JobId>,
    pub job_ids: Vec<JobId>,
}

/// `POST /environments/{id}/promote`: plans (and unless `dry_run` applies)
/// the source environment's services file here.
pub async fn promote(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<EnvironmentId>,
    Json(req): Json<forge_api_types::environment::PromoteEnvironment>,
) -> ApiResult<Json<Promotion>> {
    if req.from == id {
        return Err(ApiError::bad_request("`from` must be another environment"));
    }

    caller.authorize(Action::View, env_ref(req.from)).await?;
    caller.authorize(Action::Deploy, env_ref(id)).await?;
    let source = state.environments.get(req.from).await?;
    let target = state.environments.get(id).await?;

    if source.workspace_id != target.workspace_id {
        return Err(ApiError::bad_request("the environments belong to different workspaces"));
    }

    // The same two steps as exporting the source and applying the file here.
    let yaml = state.service_files.export_environment(req.from).await?;
    let file = FileRequest { environment: id, text: &yaml, prune: req.prune };
    let plan = state.service_files.plan(file, &caller.principal()).await?;
    let mut details = PromoteDetails {
        from: req.from,
        from_name: &source.name,
        dry_run: req.dry_run,
        prune: req.prune,
        changes: counts(&plan),
        jobs: None,
    };

    if req.dry_run {
        caller.audit(ENVIRONMENT_PROMOTE, &env_ref(id), Some(target.workspace_id), audit_value(&details)).await;

        return Ok(Json(Promotion { plan, job_id: None, job_ids: Vec::new() }));
    }

    super::service_files::authorize_plan(&caller, &plan).await?;
    super::vault::authorize_item_names(&state, &caller, plan.workspace_id, &plan.vault_items, ENVIRONMENT_PROMOTE)
        .await?;
    let who = Applier { principal: caller.principal(), context: caller.ctx() };
    let applied = state.service_files.apply(plan, &who).await?;
    super::service_files::note_deploys(&state, &caller, &applied).await;
    let job_ids: Vec<JobId> = applied.jobs.iter().map(|j| j.id).collect();
    details.changes = counts(&applied.plan);
    details.jobs = Some(&job_ids);
    caller.audit(ENVIRONMENT_PROMOTE, &env_ref(id), Some(target.workspace_id), audit_value(&details)).await;

    Ok(Json(Promotion { plan: applied.plan, job_id: job_ids.first().copied(), job_ids }))
}

/// `POST /environments/{id}/redeploy`: deploys every service of the
/// environment again. A service that cannot be deployed (not placed yet,
/// an adopted unit, or refused) is reported, not fatal.
pub async fn redeploy(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<EnvironmentId>,
) -> ApiResult<Json<forge_api_types::environment::Redeployed>> {
    caller.authorize(Action::Deploy, env_ref(id)).await?;
    let EnvironmentServices { environment: env, services } = state.environments.with_services(id).await?;
    let mut job_ids = Vec::new();
    let mut skipped = Vec::new();

    for app in services.iter().filter(|s| s.source != REMOVING_SOURCE) {
        // Each deploy authorizes and audits itself (`service.deploy`).
        match super::services::deploy_service(
            &state,
            &caller,
            app.id,
            super::services::Approvals::Caller,
            DeploySource::Manual,
        )
        .await
        {
            Ok((_, Json(jobs))) => job_ids.extend(jobs.iter().map(|j| j.id)),
            Err(e) => skipped.push(SkippedService { service: app.name.clone(), reason: e.message }),
        }
    }

    let details = RedeployDetails { services: services.len(), jobs: &job_ids, skipped: skipped.len() };
    caller.audit(ENVIRONMENT_REDEPLOY, &env_ref(id), Some(env.workspace_id), audit_value(&details)).await;

    Ok(Json(Redeployed { job_ids, skipped }))
}
