//! What a port tunnel or grant connects to (D-100): a service from the
//! [catalogue](ServiceCatalogue), a node's SSH port or a raw port of a node.
//! Authorization and audit stay with the caller.

use std::collections::HashMap;
use std::fmt;
use std::sync::Arc;

use forge_core::model::{AgentStatus, Server};
use forge_core::ports::ServerRepository;
use forge_core::tunnels::{
    LOOPBACK, NodeLabels, NodeNames, ServiceCatalogue, ServicePort, TunnelTargetKind, role_for_target,
};
use forge_core::{DomainError, ServerId, WorkspaceId};
use serde::Deserialize;

/// What the client asks to reach.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TargetSpec {
    /// `app`, `stack`, `package`, `ssh` or `raw`.
    #[schemars(with = "String")]
    pub kind: TunnelTargetKind,
    /// The service: an app by name, id or `<environment>/<name>`; a stack
    /// service as `<stack>/<service>`; a package by package id or
    /// installation id; for `ssh` and `raw` the node (label or id).
    #[serde(rename = "ref", default)]
    pub target: String,
    /// The node, when the service runs on several (or for `ssh`/`raw`).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub server_id: Option<ServerId>,
    /// Stack service name, when `ref` names the stack alone.
    #[serde(default)]
    pub service: Option<String>,
    /// Keep only these remote ports; one for a tunnel. Required for `raw`.
    #[serde(default, deserialize_with = "ports_field")]
    #[schemars(with = "Option<Vec<u16>>")]
    pub ports: Option<Vec<u16>>,
}

/// Ports as a JSON array, a comma-separated string or `"*"` (every port).
fn ports_field<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Vec<u16>>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Raw {
        List(Vec<u16>),
        Text(String),
    }
    let Some(raw) = Option::<Raw>::deserialize(d)? else { return Ok(None) };
    let mut ports = match raw {
        Raw::List(l) => l,
        Raw::Text(s) if s.trim() == "*" || s.trim().is_empty() => Vec::new(),
        Raw::Text(s) => s
            .split(',')
            .map(|p| p.trim().parse::<u16>().map_err(|_| serde::de::Error::custom(format!("bad port {p:?}"))))
            .collect::<Result<Vec<u16>, _>>()?,
    };

    if ports.contains(&0) {
        return Err(serde::de::Error::custom("ports are 1 to 65535"));
    }

    ports.sort_unstable();
    ports.dedup();

    Ok(Some(ports))
}

/// Why a target could not be resolved.
#[derive(Debug)]
pub enum TargetError {
    /// No node or service matches.
    NotFound(String),
    /// The request does not name a usable target.
    BadRequest(String),
    /// The target exists but cannot be used now.
    Conflict(String),
    /// A store read failed.
    Store(DomainError),
    /// The catalogue or the node labels could not be built.
    Internal(DomainError),
}

impl fmt::Display for TargetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotFound(m) | Self::BadRequest(m) | Self::Conflict(m) => f.write_str(m),
            Self::Store(e) | Self::Internal(e) => e.fmt(f),
        }
    }
}

/// The ports [`TunnelTargets`] reads.
#[derive(Debug)]
pub struct TargetPorts {
    pub servers: Arc<dyn ServerRepository>,
    pub catalogue: Arc<dyn ServiceCatalogue>,
    pub names: Arc<dyn NodeNames>,
}

/// Resolves tunnel and grant targets.
#[derive(Debug)]
pub struct TunnelTargets {
    servers: Arc<dyn ServerRepository>,
    catalogue: Arc<dyn ServiceCatalogue>,
    names: Arc<dyn NodeNames>,
}

impl TunnelTargets {
    /// Targets through `ports`.
    #[must_use]
    pub fn new(ports: TargetPorts) -> Self {
        let TargetPorts { servers, catalogue, names } = ports;

        Self { servers, catalogue, names }
    }

    /// One node; any failure reads as not found.
    pub async fn node(&self, id: ServerId) -> Result<Server, TargetError> {
        self.servers.get_server(id).await.map_err(|_| TargetError::NotFound("server not found".into()))
    }

    /// The node `spec` names for `ssh` and `raw`: `server_id`, else `ref` as
    /// an id, else `ref` as a node label.
    pub async fn node_of(&self, ws: WorkspaceId, spec: &TargetSpec) -> Result<Server, TargetError> {
        if let Some(id) = spec.server_id.or_else(|| spec.target.parse().ok()) {
            return self.node(id).await;
        }

        let mut servers = self.servers.list_servers(Some(ws)).await.map_err(TargetError::Store)?;
        servers.retain(|s| s.status != AgentStatus::Revoked);
        let labels = self.names.labels(Some(ws), &servers).await.map_err(TargetError::Internal)?;
        let found =
            servers.iter().find(|s| labels.get(&s.id).is_some_and(|l| *l == spec.target) || s.hostname == spec.target);

        found.cloned().ok_or_else(|| TargetError::NotFound(format!("no node named {:?}", spec.target)))
    }

    /// Resolves a target to catalogue entries: the ones of its kind that
    /// match `ref` (and `service`, `server_id`, `ports`). A raw target becomes
    /// one synthetic entry per port. `online_only` keeps nodes that are
    /// online (tunnels); grants cover offline nodes too.
    pub async fn resolve(
        &self,
        ws: WorkspaceId,
        spec: &TargetSpec,
        online_only: bool,
    ) -> Result<Vec<ServicePort>, TargetError> {
        if spec.kind == TunnelTargetKind::Raw {
            return self.raw(ws, spec).await;
        }

        let q = match (&spec.kind, &spec.service) {
            (TunnelTargetKind::Stack, Some(svc)) if !spec.target.contains('/') => format!("{}/{svc}", spec.target),
            _ => spec.target.clone(),
        };

        if q.trim().is_empty() {
            return Err(TargetError::BadRequest("`ref` names the service or node".into()));
        }

        let all = self.catalogue.catalogue(ws).await.map_err(TargetError::Internal)?;
        let mut hits: Vec<ServicePort> = all
            .into_iter()
            .filter(|e| e.kind == spec.kind && e.matches(&q))
            .filter(|e| spec.server_id.is_none_or(|s| e.server_id == s))
            .filter(|e| spec.ports.as_ref().is_none_or(|p| p.is_empty() || p.contains(&e.port)))
            .collect();

        if hits.is_empty() {
            return Err(TargetError::NotFound(format!(
                "no {} named {q:?} with those ports or on that node",
                spec.kind
            )));
        }

        if online_only {
            hits.retain(|e| e.online);

            if hits.is_empty() {
                return Err(TargetError::Conflict(format!("{q} runs on no node that is online")));
            }
        }

        Ok(hits)
    }

    /// A raw target: one synthetic entry per requested port.
    async fn raw(&self, ws: WorkspaceId, spec: &TargetSpec) -> Result<Vec<ServicePort>, TargetError> {
        let server = self.node_of(ws, spec).await?;
        let label = self.names.label(ws, &server).await.map_err(TargetError::Internal)?;
        let ports = spec.ports.clone().unwrap_or_default();

        if ports.is_empty() {
            return Err(TargetError::BadRequest("a raw target needs `ports`".into()));
        }

        Ok(ports
            .into_iter()
            .map(|port| ServicePort {
                kind: TunnelTargetKind::Raw,
                id: server.id.to_string(),
                name: label.clone(),
                stack: None,
                service: None,
                label: format!("port {port} on {label}"),
                environment_id: None,
                environment: None,
                server_id: server.id,
                server: label.clone(),
                online: server.status == AgentStatus::Online,
                port,
                proto: "tcp".into(),
                role: role_for_target(port).to_owned(),
                dial_ip: LOOPBACK.to_owned(),
            })
            .collect())
    }

    /// Target reference → the name people know it by, from the catalogue.
    pub async fn target_names(&self, ws: WorkspaceId) -> HashMap<String, String> {
        // Names only dress up a list: without the catalogue it shows ids.
        self.catalogue.catalogue(ws).await.unwrap_or_default().into_iter().map(|e| (e.id, e.name)).collect()
    }

    /// Every node's label, by id, for lists.
    pub async fn node_names(&self) -> forge_core::DomainResult<NodeLabels> {
        let servers = self.servers.list_servers(None).await?;
        let ws = servers.first().map(|s| s.workspace_id);

        self.names.labels(ws, &servers).await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    #[test]
    fn target_specs_accept_ports_as_list_csv_or_star() {
        let p = |v: Value| serde_json::from_value::<TargetSpec>(v).map(|t| t.ports);
        assert_eq!(p(json!({"kind": "app", "ref": "site"})).unwrap(), None);
        assert_eq!(p(json!({"kind": "app", "ref": "site", "ports": [5341, 80, 80]})).unwrap(), Some(vec![80, 5341]));
        assert_eq!(p(json!({"kind": "stack", "ref": "seq-b/seq", "ports": "80, 5341"})).unwrap(), Some(vec![80, 5341]));
        assert_eq!(p(json!({"kind": "ssh", "ref": "lab-b", "ports": "*"})).unwrap(), Some(vec![]));
        assert!(p(json!({"kind": "raw", "ref": "lab-b", "ports": [0]})).is_err());
        assert!(p(json!({"kind": "raw", "ref": "lab-b", "ports": "x"})).is_err());
        assert!(p(json!({"kind": "vpn", "ref": "lab-b"})).is_err(), "unknown kind");
    }
}
