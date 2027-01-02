//! The hostname a node reports after its machine was renamed (D-293).
//!
//! The stored hostname is the node's identity: a revoke asks for it, and
//! stacks and tunnels find the node by it. So it never follows the machine
//! by itself; a person who may manage the node accepts the new one.

use std::sync::Arc;

use forge_core::model::Server;
use forge_core::ports::ServerRepository;
use forge_core::tags::FactsRepository;
use forge_core::{DomainError, ServerId};
use serde::Serialize;
use serde_json::Value;

use crate::error::{NodesError, NodesResult};

/// The hostname in `facts`, when it is usable and not the stored one.
#[must_use]
pub fn reported(server: &Server, facts: &Value) -> Option<String> {
    let name = facts.get("hostname")?.as_str()?.trim();
    let usable = (1..=253).contains(&name.len()) && !name.chars().any(|c| c.is_control() || c.is_whitespace());

    (usable && name != server.hostname).then(|| name.to_owned())
}

/// An accepted hostname, as the audit log records it.
#[derive(Debug, Clone, Serialize)]
pub struct HostnameChange {
    pub from: String,
    pub to: String,
}

/// Accepts reported hostnames.
#[derive(Debug, Clone)]
pub struct Hostnames {
    pub servers: Arc<dyn ServerRepository>,
    pub facts: Arc<dyn FactsRepository>,
}

impl Hostnames {
    /// Makes `hostname` the node's stored hostname and returns the change.
    /// Refused unless the node reports exactly that name, and while
    /// another node of the workspace has it. Labels in local DNS stay.
    pub async fn accept(&self, id: ServerId, hostname: &str) -> NodesResult<HostnameChange> {
        let before = self.servers.get_server(id).await?;
        let facts = self.facts.facts_of(id).await?;

        let Some(name) = facts.and_then(|(facts, _)| reported(&before, &facts)) else {
            return Err(NodesError::bad_request("the node reports no other hostname"));
        };

        if name != hostname.trim() {
            return Err(DomainError::Conflict(format!("the node now reports `{name}`; check it and try again")).into());
        }

        if let Some(other) = self.servers.find_server_by_hostname(before.workspace_id, &name).await?
            && other.id != id
        {
            return Err(DomainError::Conflict(format!("another node already has the hostname `{name}`")).into());
        }

        self.servers.set_hostname(id, &name).await?;

        Ok(HostnameChange { from: before.hostname, to: name })
    }
}
