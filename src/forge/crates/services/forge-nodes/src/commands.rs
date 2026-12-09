//! Quick commands on one node (`POST /servers/{id}/commands`): checked here,
//! then run as an `agent_command` job, which authorizes the command's own
//! action before every step.

use std::sync::Arc;

use forge_core::model::{Job, NewJob};
use forge_core::ports::ServerRepository;
use forge_core::{AuthzContext, DomainError, EntityRef, Principal, ServerId};
use forge_jobs::JobEngine;
use serde_json::{Value, json};

use crate::error::{NodesError, NodesResult};
use crate::jobs::agent_command::{self, parse_command};

/// A command to run on a node, and who asks.
#[derive(Debug, Clone)]
pub struct CommandRequest {
    pub server: ServerId,
    /// The command, as `{"type": "ping"}` and the like.
    pub command: Value,
    pub idempotency_key: Option<String>,
    pub principal: Principal,
    pub context: AuthzContext,
}

/// The node-command use case.
#[derive(Debug, Clone)]
pub struct NodeCommands {
    pub servers: Arc<dyn ServerRepository>,
    pub jobs: Arc<JobEngine>,
}

impl NodeCommands {
    /// Checks the command and submits it as a job.
    pub async fn submit(&self, req: CommandRequest) -> NodesResult<Job> {
        parse_command(&req.command).map_err(NodesError::BadRequest)?;
        let command = &req.command;

        // Only applying an endpoint (POST /sites/{id}/apply) sends an uploaded
        // certificate's key, to that endpoint's edges.
        if command["type"] == "site" && command.pointer("/spec/tls").and_then(Value::as_str) == Some("uploaded") {
            return Err(NodesError::bad_request(
                "uploaded certificates are sent by applying the endpoint, not as a command",
            ));
        }

        // An endpoint's logs and cache are reached through the endpoint.
        if command["type"] == "site"
            && matches!(command["action"].as_str(), Some("access_log" | "error_log" | "clear_cache"))
        {
            return Err(NodesError::bad_request("use the endpoint's Logs and Clear cache instead of a command"));
        }

        // Any failure to read the node answers 404, as it always has.
        let server =
            self.servers.get_server(req.server).await.map_err(|_| DomainError::NotFound("server not found".into()))?;

        // The job engine authorizes job.create and the command's action, and
        // re-authorizes before every step.
        let job = self
            .jobs
            .submit(NewJob {
                kind: agent_command::KIND.into(),
                workspace_id: Some(server.workspace_id),
                resource: EntityRef::server(req.server),
                principal: req.principal,
                context: req.context,
                idempotency_key: req.idempotency_key,
                payload: json!({ "server_id": req.server, "command": req.command }),
                max_attempts: 3,
            })
            .await?;

        Ok(job)
    }
}
