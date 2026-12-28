//! Ports published on a node's own cluster network address (D-331).
//!
//! `mesh:8080:80` stands for "this node's address in the cluster network",
//! which differs per node. The server puts the address in before it sends
//! the spec, so a node never sees the word.

use std::net::{IpAddr, Ipv4Addr};

use super::AppSpec;

/// The word in place of the address of a published port.
pub const MESH_HOST: &str = "mesh";

/// The `host:container[/protocol]` part of a port on the mesh address.
fn on_mesh(port: &str) -> Option<&str> {
    port.strip_prefix(MESH_HOST)?.strip_prefix(':')
}

impl AppSpec {
    /// Whether a port is published on the node's mesh address.
    #[must_use]
    pub fn wants_mesh_address(&self) -> bool {
        self.ports.iter().any(|p| on_mesh(p).is_some())
    }

    /// Publishes those ports on `address` and on `127.0.0.1`, where the
    /// node's own checks and tunnels reach them. Without an address only
    /// `127.0.0.1` is left: enough to stop or remove a service on a node
    /// that left the network.
    pub fn bind_mesh_ports(&mut self, address: Option<IpAddr>) {
        if !self.wants_mesh_address() {
            return;
        }

        let mut out: Vec<String> = Vec::with_capacity(self.ports.len() + 1);

        for p in std::mem::take(&mut self.ports) {
            let bound: Vec<String> = match on_mesh(&p) {
                Some(rest) => std::iter::once(IpAddr::V4(Ipv4Addr::LOCALHOST))
                    .chain(address)
                    .map(|ip| format!("{ip}:{rest}"))
                    .collect(),
                None => vec![p],
            };

            for b in bound {
                if !out.contains(&b) {
                    out.push(b);
                }
            }
        }

        self.ports = out;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(ports: &[&str]) -> AppSpec {
        serde_json::from_value(serde_json::json!({
            "environment": "prod", "name": "web", "runtime": "container", "image": "nginx:1.28", "ports": ports,
        }))
        .unwrap()
    }

    #[test]
    fn a_mesh_port_gets_the_nodes_address_and_loopback() {
        let mut s = spec(&["mesh:8080:80", "9000:9000", "mesh:53:53/udp"]);
        s.validate().unwrap();
        s.bind_mesh_ports(Some("192.0.2.7".parse().unwrap()));
        assert_eq!(
            s.ports,
            ["127.0.0.1:8080:80", "192.0.2.7:8080:80", "9000:9000", "127.0.0.1:53:53/udp", "192.0.2.7:53:53/udp"]
        );
        assert!(!s.wants_mesh_address());
    }

    #[test]
    fn an_address_given_twice_is_published_once() {
        let mut s = spec(&["127.0.0.1:8080:80", "mesh:8080:80"]);
        s.bind_mesh_ports(None);
        assert_eq!(s.ports, ["127.0.0.1:8080:80"]);

        let mut plain = spec(&["8080:80"]);
        plain.bind_mesh_ports(Some("192.0.2.7".parse().unwrap()));
        assert_eq!(plain.ports, ["8080:80"]);
    }

    #[test]
    fn only_the_exact_word_counts() {
        assert!(spec(&["meshy:8080:80"]).validate().is_err());
        assert!(spec(&["mesh:80"]).validate().is_err());
    }
}
