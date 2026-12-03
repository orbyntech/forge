//! Running commands on edge nodes and waiting for the result.

use std::time::Duration;

use forge_core::model::{AgentStatus, JobStatus, NewJob};
use forge_core::ports::{JobRepository, ServerRepository};
use forge_core::{EntityKind, EntityRef, ServerId};
use serde_json::{Value, json};

use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

pub(crate) fn ws_ref(ws: forge_core::WorkspaceId) -> EntityRef {
    EntityRef::new(EntityKind::Workspace, ws)
}
pub(crate) fn server_ref(id: ServerId) -> EntityRef {
    EntityRef::new(EntityKind::Server, id)
}

/// Runs one agent command as a job and waits up to `wait` for its result.
pub async fn run_on_node(
    state: &AppState,
    caller: &Caller,
    server: ServerId,
    command: Value,
    wait: Duration,
) -> ApiResult<Value> {
    run_as(state, caller.principal(), caller.ctx(), server, command, wait).await
}

/// [`run_on_node`] for a stored principal (background reconcilers). The job
/// runner re-authorizes the principal before every step, as for any job.
pub async fn run_as(
    state: &AppState,
    principal: forge_core::Principal,
    context: forge_core::AuthzContext,
    server: ServerId,
    command: Value,
    wait: Duration,
) -> ApiResult<Value> {
    submit_and_wait(state, principal, context, server, command, wait, None).await
}

/// How long [`submit_and_wait`] waits for a node whose agent is offline or
/// holds no link to this server.
pub(crate) const OFFLINE_GRACE: Duration = Duration::from_secs(1);

/// Marks a command sent by the endpoint flow (after its own checks): the
/// site's id, and whether the job adds the uploaded certificate's key to a
/// site `apply` (only after authorizing the certificate's use).
#[derive(Debug, Clone, Copy)]
pub(crate) struct EndpointFlow<'a> {
    pub(crate) site: &'a str,
    pub(crate) attach_certificate: bool,
}

/// Runs `command`, optionally marked as sent by the endpoint flow.
pub(crate) async fn submit_and_wait(
    state: &AppState,
    principal: forge_core::Principal,
    context: forge_core::AuthzContext,
    server: ServerId,
    command: Value,
    wait: Duration,
    endpoint: Option<EndpointFlow<'_>>,
) -> ApiResult<Value> {
    crate::jobs::agent_command::parse_command(&command).map_err(ApiError::bad_request)?;
    let node = state.store.get_server(server).await.map_err(|_| ApiError::not_found("server not found"))?;
    let job = state
        .jobs
        .submit(NewJob {
            kind: "agent.command".into(),
            workspace_id: Some(node.workspace_id),
            resource: server_ref(server),
            principal,
            context,
            idempotency_key: None,
            payload: match endpoint {
                Some(EndpointFlow { site, attach_certificate: true }) => json!({
                    "server_id": server, "command": command,
                    crate::jobs::agent_command::ATTACH_CERTIFICATE: site,
                    crate::jobs::agent_command::FROM_ENDPOINT: site,
                }),
                Some(EndpointFlow { site, attach_certificate: false }) => {
                    json!({ "server_id": server, "command": command, crate::jobs::agent_command::FROM_ENDPOINT: site })
                }
                None => json!({ "server_id": server, "command": command }),
            },
            max_attempts: 1,
        })
        .await?;

    // A node whose agent holds no link here cannot answer within `wait`:
    // answer after a short grace with the job still running (it runs when
    // the node reconnects). The grace still reports a job that fails at
    // once (e.g. a denied step), and a link that appears meanwhile restores
    // the full wait.
    let started = tokio::time::Instant::now();
    let (deadline, grace) = (started + wait, started + wait.min(OFFLINE_GRACE));

    loop {
        let j = state.store.get_job(job.id).await?;
        let linked = node.status == AgentStatus::Online && crate::agent_hub::linked(state, server);
        let deadline = if linked { deadline } else { grace };

        match j.status {
            JobStatus::Succeeded => {
                return Ok(json!({ "job_id": j.id, "status": "succeeded", "result": j.state.get("output") }));
            }
            JobStatus::Failed | JobStatus::Cancelled => {
                return Ok(json!({ "job_id": j.id, "status": "failed", "error": j.last_error }));
            }
            _ if tokio::time::Instant::now() >= deadline => return Ok(json!({ "job_id": j.id, "status": "running" })),
            _ => tokio::time::sleep(Duration::from_millis(250)).await,
        }
    }
}
