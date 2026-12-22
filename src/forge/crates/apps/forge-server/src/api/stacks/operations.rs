//! Deploying, refreshing, logs, services and taking stacks down.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_catalog::stacks::{self as cat};
use forge_core::deploy_feed::{DeploySource, DeployTarget};
use forge_core::model::{Job, JobStatus, NewJob};
use forge_core::stacks::{Stack, StackNode};
use forge_core::{Action, EntityKind, EntityRef, ServerId, StackId};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::{StacksArea, StacksState};
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use forge_deploy_log::DeployRequest;
use forge_stacks::stacks::{Plan, open_env};

use super::*;

pub(crate) async fn submit(state: &StacksArea, caller: &Caller, stack: &Stack, payload: Value) -> ApiResult<Job> {
    Ok(state
        .jobs
        .submit(NewJob {
            kind: forge_stacks::jobs::stack::KIND.into(),
            workspace_id: Some(stack.workspace_id),
            resource: ns_ref(stack.environment_id),
            principal: caller.principal(),
            context: caller.ctx(),
            idempotency_key: None,
            payload,
            max_attempts: 2,
        })
        .await?)
}

/// One deploy job per node of the plan that runs a chosen service (all
/// nodes when `services` is empty); nodes that no longer have services get
/// a `down` job.
pub(crate) async fn deploy_jobs(
    state: &StacksArea,
    caller: &Caller,
    stack: &Stack,
    p: &Plan,
    revision: i64,
    services: &[String],
    pull: bool,
) -> ApiResult<Vec<Job>> {
    if let Some(bad) = services.iter().find(|s| !p.services().contains(*s)) {
        return Err(ApiError::bad_request(format!("unknown service `{bad}`")));
    }

    let privileged = p.report.privileged;
    if privileged {
        // Host-access settings: administrators with MFA only.
        caller.authorize(Action::StackPrivileged, ns_ref(stack.environment_id)).await?;
    }

    let wanted = cat::with_dependencies(&p.interpolated, services);
    let mut jobs = Vec::new();

    for n in &p.nodes {
        if !services.is_empty() && !n.services.iter().any(|s| wanted.contains(s)) {
            continue;
        }

        caller.authorize(Action::ServerManage, EntityRef::new(EntityKind::Server, n.server_id)).await?;
        let payload = json!({
            "stack_id": stack.id, "server_id": n.server_id, "op": "deploy", "revision": revision,
            "services": services, "pull": pull, "privileged": privileged,
        });
        jobs.push(submit(state, caller, stack, payload).await?);
    }

    if services.is_empty() {
        for old in state.stacks.list_nodes(stack.id).await? {
            if p.node(old.server_id).is_none() {
                let payload =
                    json!({ "stack_id": stack.id, "server_id": old.server_id, "op": "down", "volumes": false });
                jobs.push(submit(state, caller, stack, payload).await?);
            }
        }
    }

    if jobs.is_empty() {
        return Err(ApiError::bad_request("none of the chosen services has a node"));
    }

    Ok(jobs)
}

#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeployInput {
    /// Revision to deploy (default: the latest). An older one rolls back.
    #[serde(default)]
    pub revision: Option<i64>,
    /// Services to start (and their dependencies); empty: all.
    #[serde(default)]
    pub services: Vec<String>,
    /// Pull images even when present (`--pull always`).
    #[serde(default)]
    pub pull: bool,
}

pub async fn deploy(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
    Json(input): Json<DeployInput>,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    deploy_stack(&state, &caller, id, input, DeploySource::Stack).await
}

/// Deploys stack `id` as `caller` and records the deploy in the
/// deployments feed as started by `source`.
pub(crate) async fn deploy_stack(
    state: &StacksState,
    caller: &Caller,
    id: StackId,
    input: DeployInput,
    source: DeploySource,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    let (stack, jobs) = submit_deploy(state, caller, id, input).await?;
    note_deploy(state, caller, &stack, source, &jobs).await;

    Ok((StatusCode::ACCEPTED, Json(jobs)))
}

/// Records a stack deploy's jobs in the deployments feed.
pub(crate) async fn note_deploy(
    state: &StacksArea,
    caller: &Caller,
    stack: &Stack,
    source: DeploySource,
    jobs: &[Job],
) {
    let req = DeployRequest {
        workspace: stack.workspace_id,
        target: DeployTarget::Stack(stack.id),
        source,
        jobs: jobs.iter().map(|j| j.id).collect(),
        by: caller.principal(),
    };

    state.deploy_log.note(req).await;
}

/// Submits the jobs of [`deploy_stack`]; returns them and the stack.
async fn submit_deploy(
    state: &StacksState,
    caller: &Caller,
    id: StackId,
    input: DeployInput,
) -> ApiResult<(Stack, Vec<Job>)> {
    let stack = load(state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;
    let revision = input.revision.unwrap_or(stack.revision);

    // A stack in a Swarm cluster is one `docker stack deploy` (D-171).
    if state.swarm.swarm_of_environment(stack.environment_id).await?.is_some() {
        let action = forge_stacks::jobs::swarm_stack::StackAction::Deploy { revision };
        let job = super::swarm_stacks::start(state, caller, &stack, action).await?;

        return Ok((stack, vec![job]));
    }

    let rev =
        state.stacks.get_revision(id, revision).await?.ok_or_else(|| ApiError::not_found("revision not found"))?;
    let ns = ns_name(state, stack.environment_id).await?;
    let env = open_env(&state.envelope, id, stack.env_sealed.as_deref()).map_err(internal_with_detail)?;
    let p = plan_for(
        state,
        stack.workspace_id,
        stack.default_server,
        &ns,
        &stack.name,
        stack.dir.as_deref(),
        &rev.content,
        &env,
    )
    .await?;

    if let Err(e) = p.report.ensure(true) {
        return Err(ApiError::bad_request(e));
    }

    let jobs = deploy_jobs(state, caller, &stack, &p, revision, &input.services, input.pull).await?;
    caller
        .audit(
            forge_core::audit_actions::STACK_DEPLOY,
            &ns_ref(stack.environment_id),
            Some(stack.workspace_id),
            json!({
                "stack": stack.name, "revision": revision, "sha256": rev.sha256,
                "rollback": revision < stack.revision, "services": input.services,
                "nodes": p.nodes.iter().map(|n| &n.hostname).collect::<Vec<_>>(),
                "privileged": p.report.privileged,
                "exceptions": p.report.findings.iter().filter(|f| f.severity == cat::Severity::Privileged).map(|f| &f.message).collect::<Vec<_>>(),
            }),
        )
        .await;

    Ok((stack, jobs))
}

pub async fn services(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
    Json(input): Json<forge_api_types::stack::ServiceInput>,
) -> ApiResult<(StatusCode, Json<Job>)> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;

    if !matches!(input.action.as_str(), "start" | "stop" | "restart" | "pull") {
        return Err(ApiError::bad_request("action: start, stop, restart or pull"));
    }

    let node = node_of(&state, id, input.server_id).await?;
    if let Some(bad) = input.services.iter().find(|s| !node.services.contains(*s)) {
        return Err(ApiError::bad_request(format!("`{bad}` does not run on this node")));
    }

    let payload = json!({ "stack_id": id, "server_id": input.server_id, "op": "service", "action": input.action, "services": input.services });
    let job = submit(&state, &caller, &stack, payload).await?;
    caller
        .audit(
            forge_core::audit_actions::STACK_SERVICE,
            &ns_ref(stack.environment_id),
            Some(stack.workspace_id),
            json!({ "stack": stack.name, "server_id": input.server_id, "action": input.action, "services": input.services }),
        )
        .await;

    Ok((StatusCode::ACCEPTED, Json(job)))
}

pub(crate) async fn node_of(state: &StacksArea, id: StackId, server: ServerId) -> ApiResult<StackNode> {
    state
        .stacks
        .list_nodes(id)
        .await?
        .into_iter()
        .find(|n| n.server_id == server)
        .ok_or_else(|| ApiError::not_found("the stack is not deployed on this node"))
}

/// Refreshes `docker compose ps` on every node of the stack.
pub async fn refresh(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;
    let mut jobs = Vec::new();

    for n in state.stacks.list_nodes(id).await? {
        jobs.push(
            submit(&state, &caller, &stack, json!({ "stack_id": id, "server_id": n.server_id, "op": "ps" })).await?,
        );
    }

    Ok((StatusCode::ACCEPTED, Json(jobs)))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LogsQuery {
    #[schemars(with = "String")]
    pub server_id: ServerId,
    pub service: String,
    #[serde(default)]
    pub tail: Option<u32>,
}

pub(crate) const QUICK_WAIT: Duration = Duration::from_secs(25);

pub async fn logs(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
    Query(q): Query<LogsQuery>,
) -> ApiResult<Json<Value>> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::View, ns_ref(stack.environment_id)).await?;
    let node = node_of(&state, id, q.server_id).await?;
    if !node.services.contains(&q.service) {
        return Err(ApiError::bad_request("this service does not run on this node"));
    }

    let payload = json!({ "stack_id": id, "server_id": q.server_id, "op": "logs", "service": q.service, "tail": q.tail.unwrap_or(200).min(10_000) });
    let job = submit(&state, &caller, &stack, payload).await?;
    let deadline = tokio::time::Instant::now() + QUICK_WAIT;

    loop {
        let j = state.job_records.get_job(job.id).await?;
        match j.status {
            JobStatus::Succeeded => {
                return Ok(Json(json!({ "job_id": j.id, "logs": j.state.pointer("/output/logs") })));
            }
            JobStatus::Failed | JobStatus::Cancelled => {
                return Err(ApiError::new(
                    StatusCode::BAD_GATEWAY,
                    crate::error_codes::NODE_ERROR,
                    j.last_error.unwrap_or_default(),
                ));
            }
            _ if tokio::time::Instant::now() >= deadline => {
                return Ok(Json(json!({ "job_id": j.id, "status": "running" })));
            }
            _ => tokio::time::sleep(Duration::from_millis(200)).await,
        }
    }
}

pub async fn down(
    State(state): State<StacksState>,
    caller: Caller,
    Path(id): Path<StackId>,
    Json(input): Json<forge_api_types::stack::DownInput>,
) -> ApiResult<(StatusCode, Json<Vec<Job>>)> {
    let stack = load(&state, id).await?;
    caller.authorize(Action::StackManage, ns_ref(stack.environment_id)).await?;

    if state.swarm.swarm_of_environment(stack.environment_id).await?.is_some() {
        let action = forge_stacks::jobs::swarm_stack::StackAction::Remove;
        return Ok((
            StatusCode::ACCEPTED,
            Json(vec![super::swarm_stacks::start(&state, &caller, &stack, action).await?]),
        ));
    }

    let mut jobs = Vec::new();

    for n in state.stacks.list_nodes(id).await? {
        if input.server_id.is_some_and(|s| s != n.server_id) {
            continue;
        }

        let payload = json!({ "stack_id": id, "server_id": n.server_id, "op": "down", "volumes": input.volumes });
        jobs.push(submit(&state, &caller, &stack, payload).await?);
    }

    if jobs.is_empty() {
        return Err(ApiError::conflict("the stack is not deployed"));
    }

    caller
        .audit(
            forge_core::audit_actions::STACK_DOWN,
            &ns_ref(stack.environment_id),
            Some(stack.workspace_id),
            json!({ "stack": stack.name, "volumes_removed": input.volumes, "nodes": jobs.len() }),
        )
        .await;

    Ok((StatusCode::ACCEPTED, Json(jobs)))
}
