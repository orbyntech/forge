//! Typed upstreams for ingress endpoints.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// A typed upstream for an ingress endpoint, resolved to `host:port` by the
/// control plane before the site is rendered.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Target {
    /// A native service on a node: the node's address.
    Node { server_id: String, port: u16 },
    /// A Forge service: every node it is placed on, at its cluster
    /// network address (expanded by the control plane from the placements).
    App { service_id: String, port: u16 },
    /// Any `host:port`.
    External { address: String },
    /// A port published on a Docker Swarm's routing mesh (a stack service or
    /// a Swarm service): every node of the cluster's swarm answers on it
    /// (D-171). `service` names what publishes it, for display.
    Swarm {
        cluster_id: String,
        port: u16,
        #[serde(default)]
        service: Option<String>,
    },
}

impl Target {
    /// Resolves to `host:port`; `node_addr` maps a server id to its address.
    pub fn resolve(&self, node_addr: impl Fn(&str) -> Option<String>) -> Result<String, String> {
        match self {
            Self::Node { server_id, port } => {
                let host = node_addr(server_id).ok_or_else(|| format!("node {server_id} has no known address"))?;

                if *port == 0 {
                    return Err("port must be 1–65535".into());
                }

                Ok(if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") })
            }
            Self::App { service_id, .. } => Err(format!("service {service_id} is resolved from its placements")),
            Self::Swarm { cluster_id, .. } => Err(format!("swarm {cluster_id} is resolved from its nodes")),
            Self::External { address } => Ok(address.clone()),
        }
    }
}

/// Whether a site's typed targets include `app`.
#[must_use]
pub fn site_targets(config: &Value, app: forge_core::ServiceId) -> bool {
    let id = app.to_string();
    let routes = |v: &Value| {
        ["targets", "standby_targets"].iter().any(|k| {
            // A missing or foreign list routes nowhere.
            serde_json::from_value::<Vec<Target>>(v[*k].clone())
                .unwrap_or_default()
                .iter()
                .any(|t| matches!(t, Target::App { service_id, .. } if *service_id == id))
        })
    };

    // The default rule's targets, then each path rule's (D-169).
    routes(config) || config["spec"]["rules"].as_array().is_some_and(|rules| rules.iter().any(routes))
}
