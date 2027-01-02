//! Deploying a service to its placements.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::deploy_feed::{DeploySource, DeployTarget};
use forge_core::model::{Job, Service};
use forge_core::ports::{InstallationRepository, ServiceRepository};
use forge_core::{Action, ServerId, ServiceId, WorkspaceId};
use serde_json::json;

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::deploy::strategy::ImageChange;
use crate::error::{ApiError, ApiResult};
use crate::jobs::app::build_spec;
use crate::privileged_approval::ApprovalRules;
use forge_deploy_log::DeployRequest;

use super::*;

/// Whose approval a deploy's privileged settings rest on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Approvals {
    /// The caller's own (`stack.privileged`, MFA).
    Caller,
    /// Also an earlier MFA-approved deploy of the same settings (webhooks,
    /// whose caller never has MFA; see `privileged_approval`).
    Earlier,
}

/// Submits one action on `app`'s instance on `server` as the caller.
pub(crate) async fn submit(state: &WorkloadsState, caller: &Caller, req: Submit<'_>) -> ApiResult<Job> {
    let job = crate::service_jobs::app_action_job(crate::service_jobs::AppActionRequest {
        app: req.app,
        server: req.server,
        action: req.action,
        tail: req.tail,
        cursor: req.cursor,
        privileged_mounts: req.privileged_mounts,
        principal: caller.principal(),
        context: caller.ctx(),
        idempotency_key: None,
        pinned_digest: None,
    });

    Ok(state.jobs.submit(job).await?)
}

/// What [`submit`] runs.
pub(crate) struct Submit<'a> {
    pub(crate) app: &'a Service,
    pub(crate) server: ServerId,
    pub(crate) action: &'a str,
    pub(crate) tail: u32,
    pub(crate) cursor: &'a str,
    pub(crate) privileged_mounts: &'a [String],
}

impl<'a> Submit<'a> {
    /// `action` on `server` with no log tail and no privileged mounts.
    pub(crate) const fn plain(app: &'a Service, server: ServerId, action: &'a str) -> Self {
        Self { app, server, action, tail: 0, cursor: "", privileged_mounts: &[] }
    }
}

pub async fn deploy(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    deploy_service(&state, &caller, id, Approvals::Caller, DeploySource::Manual).await
}

/// Deploys service `id` on its nodes as `caller`, with its release strategy
/// when it follows that, else in place; records the deploy in the
/// deployments feed as started by `source`; `approvals` says whether an
/// earlier approval of its privileged settings may stand in.
pub(crate) async fn deploy_service(
    state: &WorkloadsState,
    caller: &Caller,
    id: ServiceId,
    approvals: Approvals,
    source: DeploySource,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    let app = load_own(state, id).await?;

    // The feed lists a rollout as a release, so it is not noted here.
    if state.deploy.follows_strategy(&app).await? {
        let jobs = roll_out(state, caller, &app, &ImageChange::Keep, approvals, source).await?;
        return Ok((StatusCode::ACCEPTED, Json(jobs)));
    }

    let (workspace, jobs) = submit_deploy(state, caller, id, approvals).await?;
    let req = DeployRequest {
        workspace,
        target: DeployTarget::Service(id),
        source,
        jobs: jobs.iter().map(|j| j.id).collect(),
        by: caller.principal(),
    };
    state.deploy_log.note(req).await;

    Ok((StatusCode::ACCEPTED, Json(jobs)))
}

/// Which earlier approvals a webhook may reuse now.
pub(super) fn approval_rules(state: &WorkloadsState, caller: &Caller) -> ApprovalRules {
    ApprovalRules {
        mfa_required: caller.mfa_required(),
        max_age: state.config.security.approval_max_age(),
        now: state.clock.now(),
    }
}

/// Submits the jobs of [`deploy_service`]; returns them and the service's
/// workspace.
async fn submit_deploy(
    state: &WorkloadsState,
    caller: &Caller,
    id: ServiceId,
    approvals: Approvals,
) -> ApiResult<(WorkspaceId, Vec<Job>)> {
    let (state, caller) = (state.clone(), caller.clone());
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;

    state.deploy.refuse_during_rollout(app.id).await?;

    if crate::jobs::app::adopted_unit(&app).is_some() {
        return Err(ApiError::conflict(crate::jobs::app::ADOPTED_UNIT_NO_DEPLOY));
    }

    // In a Swarm cluster the swarm places the tasks: one job on a manager.
    if state.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
        let job = super::swarm::start_service_action(
            &state.nodes,
            &caller,
            &app,
            crate::jobs::swarm_service::ServiceAction::Deploy,
        )
        .await?;
        return Ok((app.workspace_id, vec![job]));
    }

    let instances = state.store.list_instances(id).await?;
    if instances.is_empty() {
        return Err(ApiError::conflict(
            "the service is not placed on any node yet: choose its nodes first (`forge services place <service> --node <node>`, or Placement in the console)",
        ));
    }

    // Mounts outside the app folder and approved roots: checked for every node
    // before anything starts.
    let mut mounts = Vec::new();
    let mut earlier = Vec::new();

    for i in &instances {
        let m = mounts_needing_approval(&state, &app, i.server_id).await?;

        let reused = match approvals {
            Approvals::Earlier if !m.is_empty() => {
                crate::privileged_approval::covering(
                    &state.store,
                    &state.store,
                    &app,
                    i.server_id,
                    &m,
                    &approval_rules(&state, &caller),
                )
                .await?
            }
            _ => None,
        };

        if reused.is_none() {
            authorize_privileged(&caller, &app, &m).await?;
        }

        mounts.push(m);
        earlier.push(reused);
    }

    let nodes: Vec<ServerId> = instances.iter().map(|i| i.server_id).collect();
    require_fit(&state, &caller, &app, &nodes).await?;
    let installs = install_runtimes(&state, &caller, &app, &nodes).await?;
    let runtime_installs = installs.len();
    let mut jobs = installs;
    let mut approved_by = Vec::new();

    for ((i, m), reused) in instances.iter().zip(&mounts).zip(&earlier) {
        let job = match reused {
            // The approving deploy's principal and context: the job engine
            // re-checks `stack.privileged` against them at every step.
            Some(a) => {
                approved_by.push(json!({ "job": a.job, "by": a.principal.to_string(), "server_id": i.server_id }));
                state
                    .jobs
                    .submit(crate::service_jobs::app_action_job(crate::service_jobs::AppActionRequest {
                        app: &app,
                        server: i.server_id,
                        action: "deploy",
                        tail: 0,
                        cursor: "",
                        privileged_mounts: m,
                        principal: a.principal.clone(),
                        context: a.context,
                        idempotency_key: None,
                        pinned_digest: None,
                    }))
                    .await?
            }
            None => {
                let job = submit(
                    &state,
                    &caller,
                    Submit { privileged_mounts: m, ..Submit::plain(&app, i.server_id, "deploy") },
                )
                .await?;

                // This approval may stand in for a later webhook deploy.
                if !m.is_empty() && caller.ctx().mfa {
                    crate::privileged_approval::record(
                        &state.store,
                        &app,
                        i.server_id,
                        job.id,
                        crate::privileged_approval::Approver {
                            principal: caller.principal(),
                            verified: caller.mfa_proof().is_some(),
                            proof: caller.mfa_proof(),
                            at: state.clock.now(),
                        },
                        state.clock.now(),
                    )
                    .await?;
                }

                job
            }
        };

        jobs.push(job);
    }

    let privileged: Vec<&String> =
        mounts.iter().flatten().collect::<std::collections::BTreeSet<_>>().into_iter().collect();
    caller
        .audit(
            forge_core::audit_actions::SERVICE_DEPLOY,
            &ns_ref(app.environment_id),
            Some(app.workspace_id),
            json!({
                "service": app.name, "nodes": instances.len(), "privileged_mounts": privileged,
                "runtime_installs": runtime_installs, "approved_by_jobs": approved_by,
            }),
        )
        .await;

    Ok((app.workspace_id, jobs))
}

/// Starts installs of the runtimes `app` needs on `nodes` where they are
/// missing (`package.manage`, MFA-guarded): Docker Engine for a container,
/// the App Store runtimes it depends on. A deploy waits for them.
pub(crate) async fn install_runtimes(
    state: &WorkloadsState,
    caller: &Caller,
    app: &Service,
    nodes: &[ServerId],
) -> ApiResult<Vec<Job>> {
    let spec = build_spec(app, None).map_err(ApiError::bad_request)?;
    let mut installs = Vec::new();

    // A container needs Docker Engine: installed first on the nodes that
    // say they have none (see `container_runtime`).
    if spec.runtime == forge_catalog::Runtime::Container {
        let principal = caller.principal().to_string();
        let missing = crate::container_runtime::nodes_without_engine(state, &principal, nodes).await?;
        if !missing.is_empty() {
            let req = super::packages::InstallRequest {
                package: forge_catalog::apps::DOCKER_PACKAGE.to_owned(),
                version: crate::container_runtime::package_version()?.to_owned(),
                params: std::collections::BTreeMap::new(),
                server_ids: missing,
            };

            for s in super::packages::start_install(&state.nodes, caller, req).await? {
                installs.push(s.job);
            }
        }
    }

    for d in &spec.dependencies {
        let mut missing = Vec::new();

        for server in nodes {
            let have = state.store.list_installations(Some(*server)).await?;
            let ok = have.iter().any(|x| {
                x.package == d.package
                    && x.version == d.version
                    && (x.status == forge_core::model::InstallationStatus::Installed
                        || x.status.as_str().ends_with("ing"))
            });

            if !ok {
                missing.push(*server);
            }
        }

        if !missing.is_empty() {
            let req = super::packages::InstallRequest {
                package: d.package.clone(),
                version: d.version.clone(),
                params: d.params.clone(),
                server_ids: missing,
            };

            for s in super::packages::start_install(&state.nodes, caller, req).await? {
                installs.push(s.job);
            }
        }
    }

    Ok(installs)
}
