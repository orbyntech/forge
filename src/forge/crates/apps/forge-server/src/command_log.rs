//! Wires the command log (D-325) to the store, the nodes and the alert rules.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use forge_command_log::recordings::Recordings;
use forge_command_log::{CommandLog, Places, Reported};
use forge_core::command_log::{ContainerIdentity, ContainerLookup};
use forge_core::ports::AuditRecorder;
use forge_core::{DomainError, DomainResult, ServerId, Timestamp};
use forge_nodes::node_rpc::NodeRpc;
use forge_proto::messages::{ContainerAction, MAX_SESSION_COMMANDS, SessionCommand};
use forge_secrets::Envelope;

use crate::platform::Platform;

/// How long a node has to say what a container is.
const LOOKUP_WAIT: Duration = Duration::from_secs(10);

/// [`ContainerLookup`] over the node's agent.
#[derive(Debug)]
struct NodeContainers(NodeRpc);

/// The part of the node's `inspect` answer the log needs.
#[derive(Debug, serde::Deserialize)]
struct Inspected {
    name: String,
    #[serde(default)]
    labels: std::collections::BTreeMap<String, String>,
}

#[async_trait]
impl ContainerLookup for NodeContainers {
    async fn identify(&self, server: ServerId, container: &str) -> DomainResult<ContainerIdentity> {
        let inspect = forge_proto::Command::ContainerAction(ContainerAction {
            op: "inspect".into(),
            id: container.to_owned(),
            image: String::new(),
            tail: 0,
            since: String::new(),
            reveal_env: false,
            ids: Vec::new(),
        });
        let answer = self
            .0
            .call(server, "command-log", inspect, LOOKUP_WAIT)
            .await
            .map_err(|e| DomainError::Conflict(e.to_string()))?;
        let mut c: Inspected = serde_json::from_value(answer).map_err(DomainError::internal)?;

        Ok(ContainerIdentity {
            name: c.name.trim_start_matches('/').to_owned(),
            app: c.labels.remove("forge.app"),
            stack: c.labels.remove("forge.stack"),
        })
    }
}

/// The alert rules about terminals.
pub(crate) fn rules(p: &Platform) -> forge_alerts::terminal::TerminalRules {
    let store = Arc::new(p.store.clone());

    forge_alerts::terminal::TerminalRules {
        alerts: store.clone(),
        state: store.clone(),
        sessions: store,
        clock: p.clock.clone(),
    }
}

pub(crate) fn log(p: &Platform, rpc: NodeRpc, envelope: Envelope, audit: Arc<dyn AuditRecorder>) -> Arc<CommandLog> {
    let store = Arc::new(p.store.clone());

    let recordings = Recordings {
        folder: p.config.data_dir.join("recordings"),
        envelope,
        known: store.clone(),
        settings: store.clone(),
        alarms: Arc::new(rules(p)),
        audit,
        clock: p.clock.clone(),
    };

    Arc::new(CommandLog {
        recordings,
        log: store.clone(),
        places: Places {
            servers: store.clone(),
            services: store.clone(),
            stacks: store.clone(),
            tenancy: store.clone(),
            nodes: store,
        },
        containers: Arc::new(NodeContainers(rpc)),
        watcher: Arc::new(rules(p)),
        clock: p.clock.clone(),
        keep_days: p.config.audit.command_days,
        placing: forge_command_log::Placing::default(),
    })
}

/// The commands of a heartbeat, at most as many as a node may send.
pub(crate) fn reported(sent: Vec<SessionCommand>) -> Vec<Reported> {
    sent.into_iter()
        .take(MAX_SESSION_COMMANDS)
        .map(|c| Reported {
            run: c.run,
            seq: c.seq,
            session: c.session,
            at: Timestamp(c.at_ms),
            command: c.command,
            directory: c.directory,
            account: c.account,
            typed: c.typed,
            truncated: c.truncated,
            skipped: c.skipped,
        })
        .collect()
}
