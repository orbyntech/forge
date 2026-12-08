//! A fabric's spec, its address layout and leases.

use std::net::Ipv4Addr;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::*;

/// How nodes reach each other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FabricMode {
    /// Encrypted WireGuard mesh (default): works across sites, clouds and NAT.
    #[default]
    Mesh,
    /// Legacy value only: routed mode was offered but never applied to
    /// nodes. New specs are refused (`validate`); a stored routed network is
    /// shown as a mesh and becomes one on its next **Apply network**.
    Routed,
}

/// The desired network of one cluster.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FabricSpec {
    pub subnet: Cidr,
    #[serde(default)]
    pub mode: FabricMode,
    /// Internal DNS domain, e.g. `lab.forge.internal`.
    pub domain: String,
    /// WireGuard listen port on every node.
    #[serde(default = "default_port")]
    pub port: u16,
    /// Manual public endpoints (`host:port`) per node id, e.g. a port
    /// forward on a home router. Nodes without one are reached on their
    /// address when it is public, else they dial out (behind NAT).
    #[serde(default)]
    pub endpoints: std::collections::BTreeMap<String, String>,
}

fn default_port() -> u16 {
    51820
}

impl FabricSpec {
    pub fn validate(&self) -> Result<(), String> {
        if self.mode != FabricMode::Mesh {
            return Err("routed mode is not supported; use \"mesh\" (the encrypted WireGuard mesh)".into());
        }

        let p = self.subnet.prefix();
        if !(16..=24).contains(&p) {
            return Err("the cluster subnet must be between /16 and /24".into());
        }

        if !self.subnet.is_private() {
            return Err("the cluster subnet must be a private range (10/8, 172.16/12, 192.168/16 or 100.64/10)".into());
        }

        let d = &self.domain;
        let label_ok = |l: &str| {
            !l.is_empty()
                && l.len() <= 63
                && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
                && !l.starts_with('-')
                && !l.ends_with('-')
        };

        if d.len() > 200 || !d.contains('.') || !d.split('.').all(label_ok) {
            return Err(format!("{d:?} is not a valid domain"));
        }

        if self.port < 1024 {
            return Err("the WireGuard port must be 1024 or higher".into());
        }

        for (node, ep) in &self.endpoints {
            valid_endpoint(ep).map_err(|e| format!("endpoint of {node}: {e}"))?;
        }

        Ok(())
    }

    pub fn layout(&self) -> Layout {
        Layout::of(self.subnet)
    }
}

/// The fixed regions of a cluster subnet.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Layout {
    pub subnet: Cidr,
    /// Gateway / ingress VIPs: offsets `1..=15`.
    pub reserved: (u64, u64),
    /// Node mesh addresses (offsets, inclusive).
    pub nodes: (u64, u64),
    /// Service VIP addresses (offsets, inclusive).
    pub services: (u64, u64),
    /// Prefix of a per-node instance block.
    pub block_prefix: u8,
    /// Index of the first node block (in units of `block_prefix` networks).
    pub first_block: u64,
    /// Number of node blocks.
    pub blocks: u64,
}

impl Layout {
    pub fn of(subnet: Cidr) -> Self {
        let size = subnet.size();

        if subnet.prefix() <= 20 {
            // Large: first /24 = reserved + nodes, second /24 = services, /24 per node from the 10th.
            let blocks = size / 256;
            Layout {
                subnet,
                reserved: (1, 15),
                nodes: (16, 254),
                services: (256, 511),
                block_prefix: 24,
                first_block: 10,
                blocks: blocks.saturating_sub(10),
            }
        } else {
            // Small: everything in /28 units after the first 96 addresses.
            Layout {
                subnet,
                reserved: (1, 15),
                nodes: (16, 31),
                services: (32, 95),
                block_prefix: 28,
                first_block: 6,
                blocks: (size / 16).saturating_sub(6),
            }
        }
    }
    pub fn max_nodes(&self) -> u64 {
        self.blocks.min(self.nodes.1 - self.nodes.0 + 1)
    }
    pub(super) fn block(&self, i: u64) -> Option<Cidr> {
        (i < self.blocks).then(|| self.subnet.subnet(self.block_prefix, self.first_block + i)).flatten()
    }
    pub(super) fn offset(&self, ip: Ipv4Addr) -> Option<u64> {
        self.subnet.contains(ip).then(|| u64::from(u32::from(ip) - u32::from(self.subnet.first())))
    }
}

/// What a lease is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeaseKind {
    /// A node's address on the mesh (a `/32`).
    Node,
    /// A node's block for the instances it runs.
    Block,
    /// A service's stable virtual IP (a `/32`).
    Service,
}

impl LeaseKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            LeaseKind::Node => "node",
            LeaseKind::Block => "block",
            LeaseKind::Service => "service",
        }
    }
}

impl FromStr for LeaseKind {
    type Err = String;
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "node" => Ok(LeaseKind::Node),
            "block" => Ok(LeaseKind::Block),
            "service" => Ok(LeaseKind::Service),
            _ => Err(format!("unknown lease kind {s:?}")),
        }
    }
}

/// One assignment of addresses to an owner (a node or a service id).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lease {
    pub kind: LeaseKind,
    pub owner: String,
    pub cidr: Cidr,
    /// Set by hand; never moved by the allocator.
    #[serde(default)]
    pub pinned: bool,
}
