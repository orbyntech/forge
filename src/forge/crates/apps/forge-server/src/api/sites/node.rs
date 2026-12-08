//! Running commands on edge nodes and waiting for the result.

use std::sync::Arc;
use std::time::Duration;

use forge_core::model::{AgentStatus, JobStatus, NewJob};
use forge_core::ports::{JobRepository, ServerRepository};
use forge_core::{EntityRef, ServerId};
use forge_jobs::JobEngine;
use serde_json::{Value, json};

use crate::agent_hub::CommandQueue;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::agent_command::NodeCommand;
use crate::platform::Platform;

/// Runs one agent command as a job and waits up to `wait` for its result.
pub async fn run_on_node(
    state: &crate::platform::Platform,
    caller: &Caller,
    server: ServerId,
    command: NodeCommand,
    wait: Duration,
) -> ApiResult<Value> {
    run_as(state, caller.principal(), caller.ctx(), server, command, wait).await
}

/// [`run_on_node`] for a stored principal (background reconcilers). The job
/// runner re-authorizes the principal before every step, as for any job.
pub async fn run_as(
    state: &crate::platform::Platform,
    principal: forge_core::Principal,
    context: forge_core::AuthzContext,
    server: ServerId,
    command: NodeCommand,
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
    state: &Platform,
    principal: forge_core::Principal,
    context: forge_core::AuthzContext,
    server: ServerId,
    command: NodeCommand,
    wait: Duration,
    endpoint: Option<EndpointFlow<'_>>,
) -> ApiResult<Value> {
    NodeJobRunner::from_platform(state).submit_and_wait(principal, context, server, command, wait, endpoint).await
}

/// What running a command on a node as a job needs, without the rest of
/// the platform: an area's state holds one instead of [`Platform`].
#[derive(Debug, Clone)]
pub struct NodeJobRunner {
    servers: Arc<dyn ServerRepository>,
    job_reads: Arc<dyn JobRepository>,
    jobs: Arc<JobEngine>,
    hub: Arc<CommandQueue>,
    /// See [`crate::agent_hub::link_window`].
    link_window: Duration,
}

impl NodeJobRunner {
    /// The runner over the platform's store, job engine and agent hub.
    #[must_use]
    pub fn from_platform(state: &Platform) -> Self {
        Self {
            servers: Arc::new(state.store.clone()),
            job_reads: Arc::new(state.store.clone()),
            jobs: state.jobs.clone(),
            hub: state.hub.clone(),
            link_window: crate::agent_hub::link_window(state.config.heartbeat_hold_secs),
        }
    }

    /// [`run_on_node`] with this runner.
    pub async fn run(
        &self,
        caller: &Caller,
        server: ServerId,
        command: NodeCommand,
        wait: Duration,
    ) -> ApiResult<Value> {
        self.submit_and_wait(caller.principal(), caller.ctx(), server, command, wait, None).await
    }

    /// Runs `command`, optionally marked as sent by the endpoint flow.
    async fn submit_and_wait(
        &self,
        principal: forge_core::Principal,
        context: forge_core::AuthzContext,
        server: ServerId,
        command: NodeCommand,
        wait: Duration,
        endpoint: Option<EndpointFlow<'_>>,
    ) -> ApiResult<Value> {
        let command = command.to_value()?;
        crate::jobs::agent_command::parse_command(&command).map_err(ApiError::bad_request)?;
        let node = self.servers.get_server(server).await.map_err(|_| ApiError::not_found("server not found"))?;
        let job = self
            .jobs
            .submit(NewJob {
                kind: crate::jobs::agent_command::KIND.into(),
                workspace_id: Some(node.workspace_id),
                resource: EntityRef::server(server),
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
            let j = self.job_reads.get_job(job.id).await?;
            let linked = node.status == AgentStatus::Online && self.hub.polled_within(server, self.link_window);
            let deadline = if linked { deadline } else { grace };

            match j.status {
                JobStatus::Succeeded => {
                    return Ok(json!({ "job_id": j.id, "status": "succeeded", "result": j.state.get("output") }));
                }
                JobStatus::Failed | JobStatus::Cancelled => {
                    return Ok(json!({ "job_id": j.id, "status": "failed", "error": j.last_error }));
                }
                _ if tokio::time::Instant::now() >= deadline => {
                    return Ok(json!({ "job_id": j.id, "status": "running" }));
                }
                _ => tokio::time::sleep(Duration::from_millis(250)).await,
            }
        }
    }
}
