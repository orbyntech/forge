//! Setting a node's DNS label (`PUT /servers/{id}/dns-name`).

use super::*;
use crate::{NodesError, NodesResult};

/// A node's label before and after a change.
#[derive(Debug)]
pub struct LabelChange {
    /// The label before.
    pub old: Option<NodeLabel>,
    /// The label now.
    pub label: Option<String>,
    /// A user set it (else it went back to a derived one).
    pub explicit: bool,
    /// The node's full name now.
    pub name: Option<String>,
}

impl Names {
    /// Sets `server`'s label (unique in its workspace); an empty one goes
    /// back to a derived label no other node holds. Set and derived labels
    /// share one namespace: another node's label is a conflict.
    pub async fn set_label(&self, server: &Server, label: &str) -> NodesResult<LabelChange> {
        let id = server.id;
        let label = label.trim();

        if !label.is_empty() {
            forge_catalog::names::check_label(label).map_err(NodesError::BadRequest)?;
        }

        let ws = server.workspace_id;
        let before = self.fleet(ws).await.map_err(DomainError::internal)?;
        let old = before.labels.get(&id).cloned();
        let new = (!label.is_empty()).then_some(label);
        let stored = self.stored_labels(ws).await.map_err(DomainError::internal)?;

        // Set and derived labels share one environment: never take another node's.
        let holder = |l: &str| stored.iter().find(|(o, (sl, _))| **o != id && sl == l).map(|(o, _)| *o);
        let in_use = |l: &str, other: ServerId| {
            let shown = before
                .servers
                .iter()
                .find(|s| s.id == other)
                .map_or_else(|| other.to_string(), |s| s.display_name.clone().unwrap_or_else(|| s.hostname.clone()));
            DomainError::Conflict(format!("`{l}` is in use by node {shown}; rename that node first"))
        };

        let (chosen, explicit) = match new {
            Some(l) => {
                if let Some(other) = holder(l) {
                    return Err(in_use(l, other).into());
                }

                (l.to_owned(), true)
            }
            // Back to a derived label that no other node holds.
            None => {
                let taken = stored.iter().filter(|(o, _)| **o != id).map(|(_, (l, _))| l.clone()).collect();
                (free_label(server, &taken), false)
            }
        };

        match self.ports.servers.set_node_label(id, ws, &chosen, explicit, self.ports.clock.now()).await {
            Err(DomainError::Conflict(_)) => {
                let m = format!("another node of this workspace is already named `{chosen}`");

                return Err(DomainError::Conflict(m).into());
            }
            r => r?,
        }

        let after = self.fleet(ws).await.map_err(DomainError::internal)?;
        let name = node_name(&after, id).map(|r| r.name.clone());
        let label = after.labels.get(&id).map(|l| l.label.clone());

        Ok(LabelChange { old, label, explicit, name })
    }

    /// Sets the runtime suffix (already checked; empty clears it).
    pub async fn set_suffix(&self, suffix: &str) -> DomainResult<()> {
        self.suffix.set(suffix, self.ports.clock.now()).await
    }
}
