//! The cluster network as the server's API returns and takes it.

use forge_catalog::fabric::{FabricSpec, Lease, LeaseKind};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A member node as `GET /fabric` lists it.
#[derive(Debug, Deserialize)]
pub(super) struct Member {
    pub(super) id: String,
    pub(super) name: String,
    #[serde(default)]
    pub(super) address: Option<String>,
    #[serde(default)]
    pub(super) status: Option<String>,
}

/// One node's reconcile state inside `status.nodes`.
#[derive(Debug, Default, Deserialize)]
pub(super) struct NodeStatus {
    #[serde(default)]
    pub(super) state: Option<String>,
    #[serde(default)]
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) network: Option<String>,
    #[serde(default)]
    pub(super) network_error: Option<String>,
}

/// `GET /api/v1/clusters/{id}/fabric`.
#[derive(Debug, Deserialize)]
pub(super) struct FabricView {
    #[serde(default)]
    pub(super) spec: Option<FabricSpec>,
    #[serde(default)]
    pub(super) pins: Option<Value>,
    #[serde(default)]
    pub(super) leases: Option<Vec<Lease>>,
    #[serde(default)]
    pub(super) status: Option<Value>,
    #[serde(default)]
    pub(super) members: Vec<Member>,
}

impl FabricView {
    pub(super) fn node_status(&self, id: &str) -> NodeStatus {
        let raw = self.status.as_ref().and_then(|s| s.get("nodes")).and_then(|n| n.get(id)).cloned();

        // A missing or unreadable entry reads as "no result yet".
        raw.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
    }

    pub(super) fn applied(&self) -> bool {
        self.status.as_ref().is_some_and(|s| s.get("applied_by").is_some())
    }

    pub(super) fn node_ip(&self, id: &str) -> Option<String> {
        self.leases
            .as_ref()?
            .iter()
            .find(|l| l.kind == LeaseKind::Node && l.owner == id)
            .map(|l| l.cidr.first().to_string())
    }
}

/// `POST .../fabric/suggest`.
#[derive(Debug, Deserialize)]
pub(super) struct Suggestion {
    pub(super) subnet: String,
    pub(super) domain: String,
}

/// `PUT .../fabric`.
#[derive(Debug, Serialize)]
pub(super) struct FabricInput<'a> {
    pub(super) spec: &'a FabricSpec,
    pub(super) pins: Value,
}

/// The answer to `PUT .../fabric`.
#[derive(Debug, Deserialize)]
pub(super) struct FabricSaved {
    #[serde(default)]
    pub(super) restarts_containers: bool,
    #[serde(default)]
    pub(super) redeploy_nodes: Vec<String>,
}
