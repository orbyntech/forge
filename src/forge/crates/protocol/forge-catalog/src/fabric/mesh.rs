//! The mesh model and the per-node peer planner.

use std::net::Ipv4Addr;

use serde::{Deserialize, Serialize};

use super::*;

/// One node as the mesh planner sees it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MeshNode {
    pub id: String,
    /// Real address (IPv4 literal or host name) the agent connected from / reports.
    pub address: String,
    /// Manual public endpoint, overriding `address`.
    pub endpoint: Option<String>,
    pub public_key: Option<String>,
    pub mesh_ip: Cidr,
    pub block: Cidr,
    /// Can forward between peers (Linux).
    pub can_relay: bool,
}

impl MeshNode {
    /// Reachable from anywhere: a manual endpoint, a public IPv4 address, or a
    /// host name (assumed to resolve publicly).
    pub fn is_public(&self) -> bool {
        self.endpoint.is_some()
            || match self.address.parse::<Ipv4Addr>() {
                Ok(ip) => Cidr::new(ip, 32).is_ok_and(|c| !c.is_private()) && !ip.is_loopback(),
                Err(_) => !self.address.is_empty(),
            }
    }
    fn lan(&self) -> Option<Cidr> {
        self.address.parse::<Ipv4Addr>().ok().and_then(|ip| Cidr::new(ip, 24).ok())
    }
    fn endpoint_or(&self, port: u16) -> String {
        self.endpoint.clone().unwrap_or_else(|| format!("{}:{port}", self.address))
    }
}

/// A WireGuard peer of one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub public_key: String,
    #[serde(default)]
    pub endpoint: Option<String>,
    pub allowed_ips: Vec<Cidr>,
    #[serde(default)]
    pub keepalive: Option<u16>,
}

/// The desired WireGuard state of one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MeshConfig {
    pub iface: String,
    /// The node's mesh address, with the cluster prefix (e.g. `10.64.0.16/16`).
    pub address: String,
    pub port: u16,
    pub mtu: u16,
    pub peers: Vec<Peer>,
    /// Forward packets between peers (this node relays for NATed sites).
    #[serde(default)]
    pub forward: bool,
    /// Names under the cluster's internal domain and their mesh addresses
    /// (`node-1.lab.forge.internal`, `api.payments.lab.forge.internal`),
    /// written to a Forge-managed block of the node's hosts file.
    #[serde(default)]
    pub hosts: Vec<HostEntry>,
}

/// One hosts-file line managed by Forge.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostEntry {
    pub name: String,
    pub ip: Ipv4Addr,
}

/// A host name under an internal domain: lowercase DNS labels.
#[must_use]
pub fn valid_hostname(n: &str) -> bool {
    n.len() <= 253
        && n.split('.').all(|l| {
            !l.is_empty()
                && l.len() <= 63
                && !l.starts_with('-')
                && !l.ends_with('-')
                && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}

impl MeshConfig {
    pub fn validate(&self) -> Result<(), String> {
        valid_fabric_iface(&self.iface)?;
        let (ip, prefix) = self.address.split_once('/').ok_or("address needs a prefix")?;
        ip.parse::<Ipv4Addr>().map_err(|_| "address is not IPv4")?;
        prefix.parse::<u8>().ok().filter(|p| (16..=32).contains(p)).ok_or("bad address prefix")?;

        if self.port < 1024 || !(1280..=1500).contains(&self.mtu) {
            return Err("port or MTU out of range".into());
        }

        for p in &self.peers {
            valid_key(&p.public_key)?;

            if let Some(e) = &p.endpoint {
                valid_endpoint(e)?;
            }
        }

        if self.hosts.len() > 4096 {
            return Err("too many host names".into());
        }

        if let Some(h) = self.hosts.iter().find(|h| !valid_hostname(&h.name)) {
            return Err(format!("invalid host name `{}`", h.name));
        }

        Ok(())
    }

    /// The wg-quick / WireGuard-for-Windows configuration. The private key is
    /// added by the node itself and never leaves it.
    pub fn render(&self, private_key: &str) -> String {
        let mut s = format!(
            "# Managed by Orbyn Forge. Changes are overwritten.\n[Interface]\nPrivateKey = {private_key}\nAddress = {}\nListenPort = {}\nMTU = {}\n",
            self.address, self.port, self.mtu
        );

        for p in &self.peers {
            s.push_str(&format!("\n[Peer]\nPublicKey = {}\n", p.public_key));

            if let Some(e) = &p.endpoint {
                s.push_str(&format!("Endpoint = {e}\n"));
            }

            let ips: Vec<String> = p.allowed_ips.iter().map(ToString::to_string).collect();
            s.push_str(&format!("AllowedIPs = {}\n", ips.join(", ")));

            if let Some(k) = p.keepalive {
                s.push_str(&format!("PersistentKeepalive = {k}\n"));
            }
        }

        s
    }
}

/// Plan one node's peers.
///
/// * Public nodes (and nodes on the same private /24) connect directly.
/// * A node behind NAT dials the public nodes and keeps the mapping open.
/// * Two NATed nodes on different networks cannot reach each other: their
///   traffic goes through the relay (the first public Linux node), whose peer
///   entry carries the other node's addresses, and the relay forwards.
///
/// Returns the config and the ids of peers that are unreachable (no key yet,
/// or no relay available).
pub fn plan_mesh(
    spec: &FabricSpec,
    iface: &str,
    nodes: &[MeshNode],
    me: &str,
) -> Result<(MeshConfig, Vec<String>), String> {
    let me_node = nodes.iter().find(|n| n.id == me).ok_or("node is not in the cluster")?;
    let relay = nodes.iter().find(|n| n.is_public() && n.can_relay && n.public_key.is_some());
    let same_lan =
        |a: &MeshNode, b: &MeshNode| !a.is_public() && !b.is_public() && a.lan().is_some() && a.lan() == b.lan();
    let mut peers: Vec<(String, Peer)> = Vec::new();
    let mut unreachable = Vec::new();
    let mut via_relay: Vec<Cidr> = Vec::new();
    let mut forward = false;

    for p in nodes.iter().filter(|n| n.id != me) {
        let Some(key) = &p.public_key else {
            unreachable.push(p.id.clone());
            continue;
        };

        let allowed = vec![p.mesh_ip, p.block];
        let direct = p.is_public() || me_node.is_public() || same_lan(me_node, p);
        if direct {
            let endpoint = (p.is_public() || same_lan(me_node, p)).then(|| p.endpoint_or(spec.port));
            let keepalive = (!me_node.is_public()).then_some(NAT_KEEPALIVE);
            peers.push((p.id.clone(), Peer { public_key: key.clone(), endpoint, allowed_ips: allowed, keepalive }));

            // The relay forwards for NATed nodes that cannot reach each other.
            if relay.is_some_and(|r| r.id == me) && !p.is_public() {
                forward = true;
            }
        } else if relay.is_some() {
            via_relay.extend(allowed);
        } else {
            unreachable.push(p.id.clone());
        }
    }

    if !via_relay.is_empty() {
        let r = relay.ok_or("no relay")?;
        match peers.iter_mut().find(|(id, _)| *id == r.id) {
            Some((_, peer)) => peer.allowed_ips.extend(via_relay),
            None => unreachable.push(r.id.clone()),
        }
    }

    let config = MeshConfig {
        iface: iface.to_owned(),
        address: format!("{}/{}", me_node.mesh_ip.first(), spec.subnet.prefix()),
        port: spec.port,
        mtu: MESH_MTU,
        peers: peers.into_iter().map(|(_, p)| p).collect(),
        forward,
        hosts: Vec::new(),
    };

    Ok((config, unreachable))
}
