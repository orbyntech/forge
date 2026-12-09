//! Mesh interface and network names, and their validation.

// ------------------------------------------------------------------ mesh

/// Interface name of a cluster's mesh on every node (`forge` + 6 id chars,
/// within the 15-character Linux limit).
pub fn interface_name(cluster_id: &str) -> String {
    let tail: String = cluster_id.chars().filter(char::is_ascii_alphanumeric).take(6).collect();
    format!("forge{}", tail.to_lowercase())
}

/// MTU of the mesh: 1500 minus the WireGuard/UDP/IPv4 overhead.
pub const MESH_MTU: u16 = 1420;
/// Docker name of a node's cluster container network for `iface`: a routed
/// bridge on the node's instance block (D-172).
#[must_use]
pub fn network_name(iface: &str) -> String {
    format!("forge-{iface}")
}

/// Prefix of every container network's Linux bridge device.
pub const NETWORK_BRIDGE_PREFIX: &str = "fg";

/// Linux bridge device of the container network for `iface`: `fg` plus the
/// first 8 characters of the interface (within the 15-character limit).
#[must_use]
pub fn network_bridge(iface: &str) -> String {
    let head: String = iface.chars().take(8).collect();

    format!("{NETWORK_BRIDGE_PREFIX}{head}")
}

/// Keep-alive for nodes behind NAT, so their mapping stays open.
pub const NAT_KEEPALIVE: u16 = 25;

fn valid_iface(s: &str) -> Result<(), String> {
    if s.is_empty() || s.len() > 15 || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(format!("{s:?} is not a valid interface name"));
    }

    Ok(())
}

/// A fabric interface: only Forge's own `forge…` names, so fabric commands
/// (which need only `server.manage` for `status`) cannot read or change
/// other WireGuard interfaces such as remote-access gateways (`fgacc…`).
pub(super) fn valid_fabric_iface(s: &str) -> Result<(), String> {
    valid_iface(s)?;

    if !s.starts_with("forge") {
        return Err(format!("{s:?} is not a Forge network interface"));
    }

    Ok(())
}

/// `host:port` with a plain host name or IPv4 address.
pub fn valid_endpoint(s: &str) -> Result<(), String> {
    let (h, p) = s.rsplit_once(':').ok_or("expected host:port")?;
    if p.parse::<u16>().map_err(|_| format!("{p:?} is not a port"))? == 0 {
        return Err("port 0 is not a usable port".into());
    }

    if h.is_empty() || h.len() > 253 || !h.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-') {
        return Err(format!("{h:?} is not a host name or IPv4 address"));
    }

    Ok(())
}

/// A base64 WireGuard public key (32 bytes → 44 characters).
pub fn valid_key(s: &str) -> Result<(), String> {
    if s.len() != 44
        || !s.ends_with('=')
        || !s[..43].bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/')
    {
        return Err("not a WireGuard public key".into());
    }

    Ok(())
}
