//! The addresses a node can advertise to other nodes, read from its facts.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// One address a node could advertise to the swarm.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AddressChoice {
    pub address: String,
    /// `mesh` (the Forge fabric), `interface`, `primary` or `agent` (where
    /// the agent connects from).
    pub source: AddressSource,
    /// Interface name, when known.
    pub interface: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AddressSource {
    Mesh,
    Primary,
    Interface,
    Agent,
}

/// The addresses a node can advertise, best first: the mesh address (works
/// across NAT and sites), then the node's primary address, its other
/// interfaces and where the agent connects from. Loopback, link-local and
/// container bridges are left out.
#[must_use]
pub fn address_choices(mesh: Option<&str>, facts: Option<&Value>, live: Option<&str>) -> Vec<AddressChoice> {
    let mut out: Vec<AddressChoice> = Vec::new();
    let mut add = |address: &str, source: AddressSource, interface: &str| {
        let Ok(ip) = address.parse::<std::net::IpAddr>() else { return };
        let link_local = match ip {
            std::net::IpAddr::V4(v4) => v4.is_link_local(),
            std::net::IpAddr::V6(v6) => v6.segments()[0] & 0xffc0 == 0xfe80,
        };

        let bridge = interface.starts_with("docker") || interface.starts_with("br-") || interface.starts_with("veth");

        if ip.is_loopback() || ip.is_unspecified() || link_local || bridge || out.iter().any(|c| c.address == address) {
            return;
        }

        out.push(AddressChoice { address: address.to_owned(), source, interface: interface.to_owned() });
    };

    if let Some(m) = mesh {
        add(m, AddressSource::Mesh, "");
    }

    if let Some(f) = facts {
        if let Some(a) = f["address"].as_str() {
            add(a, AddressSource::Primary, "");
        }

        for i in f["interfaces"].as_array().into_iter().flatten() {
            if let Some(a) = i["address"].as_str() {
                add(a, AddressSource::Interface, i["name"].as_str().unwrap_or_default());
            }
        }
    }

    if let Some(l) = live {
        add(l, AddressSource::Agent, "");
    }

    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn mesh_address_comes_first_and_noise_is_dropped() {
        let facts = json!({"address": "192.0.2.10", "interfaces": [
            {"name": "eth0", "address": "192.0.2.10"},
            {"name": "docker0", "address": "172.17.0.1"},
            {"name": "lo", "address": "127.0.0.1"},
            {"name": "eth1", "address": "198.51.100.4"},
            {"name": "eth0", "address": "fe80::1"}
        ]});
        let c = address_choices(Some("100.64.0.3"), Some(&facts), Some("203.0.113.9"));
        let addrs: Vec<_> = c.iter().map(|c| c.address.as_str()).collect();
        assert_eq!(addrs, vec!["100.64.0.3", "192.0.2.10", "198.51.100.4", "203.0.113.9"]);
        assert_eq!(c[0].source, AddressSource::Mesh);
        assert_eq!(c[2].interface, "eth1");
        assert!(address_choices(None, None, None).is_empty());
    }
}
