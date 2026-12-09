//! Fabric operations run by the node helper, and network states.

use serde::{Deserialize, Serialize};

use super::*;

/// Operations the agent's fabric command runs (as root, in the helper).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum FabricOp {
    /// Install WireGuard if it is missing.
    Install,
    /// Create the node's key pair for `iface` if missing; returns the public key only.
    Key { iface: String },
    /// Bring the interface to `config` (addresses, peers, routes, forwarding).
    Apply { config: Box<MeshConfig> },
    /// Peers with their last handshake and traffic.
    Status { iface: String },
    /// Take the interface down and delete its configuration and key.
    Remove { iface: String },
    /// Ensure the node's container network for `iface` exists with exactly
    /// this subnet, MTU and routed gateway mode. Recreates it only when the
    /// subnet differs and no container is attached. Linux only.
    NetworkEnsure { iface: String, subnet: Cidr, mtu: u16 },
    /// Remove the node's container network for `iface` if it exists and has
    /// no attached containers; with containers attached, returns an error
    /// naming them.
    NetworkRemove { iface: String },
}

impl FabricOp {
    pub fn validate(&self) -> Result<(), String> {
        match self {
            FabricOp::Install => Ok(()),
            FabricOp::Key { iface }
            | FabricOp::Status { iface }
            | FabricOp::Remove { iface }
            | FabricOp::NetworkRemove { iface } => valid_fabric_iface(iface),
            FabricOp::Apply { config } => config.validate(),
            FabricOp::NetworkEnsure { iface, subnet, mtu } => {
                valid_fabric_iface(iface)?;

                if !(20..=28).contains(&subnet.prefix()) {
                    return Err(format!("container network subnet {subnet} must be a /20 to /28"));
                }

                if !(1280..=1500).contains(mtu) {
                    return Err(format!("container network MTU {mtu} must be 1280 to 1500"));
                }

                Ok(())
            }
        }
    }
}

/// Interfaces whose addresses a node never offers as reachable from
/// outside: loopback, Forge's own tunnels and container bridges (only
/// reachable from the node itself). Used for the `interfaces` fact.
#[must_use]
pub fn offerable_interface(name: &str) -> bool {
    const SKIP: &[&str] =
        &["lo", "forge", "fgacc", "docker", "br-", "veth", "cni", "flannel", "cali", "vxlan", "kube", "virbr", "wg"];
    !name.is_empty() && !SKIP.iter().any(|p| name.starts_with(p))
}

/// A node's container-network state in a fabric's status (`network`).
/// The network is up.
pub const NETWORK_OK: &str = "ok";
/// Docker is missing or older than 28; retried when its version changes.
pub const NETWORK_UNSUPPORTED: &str = "unsupported";
/// The node has no instance block leased yet.
pub const NETWORK_WAITING_BLOCK: &str = "waiting for a block";
/// The node failed to create the network (an overlapping Docker network, a
/// failed sysctl, an unreachable node); retried on the repair pass.
pub const NETWORK_FAILED: &str = "failed";
