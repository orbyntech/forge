//! Checks of a [`DockerOp`] before a node runs it, and the subnet helpers.

use std::collections::BTreeMap;

use super::*;

/// An image id (`sha256:<hex>` or a short hex id) or an image reference.
fn image_ok(s: &str) -> bool {
    let hex = s.strip_prefix("sha256:").unwrap_or(s);
    (hex.len() >= 12 && hex.len() <= 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
        || crate::apps::valid_image_ref(s)
}

/// Docker object names and ids: letters, digits, `_`, `.`, `-`.
fn name_ok(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

fn labels_ok(l: &BTreeMap<String, String>) -> bool {
    l.len() <= MAX_LABELS
        && l.iter()
            .all(|(k, v)| name_ok(k) && !k.starts_with("forge.") && v.len() <= 1024 && !v.chars().any(char::is_control))
}

/// A network subnet: IPv4 /16 to /30 or IPv6 /48 to /124, never loopback,
/// link-local, multicast or unspecified (a wide subnet would take routes
/// from the node).
pub fn subnet(c: &str) -> Option<(std::net::IpAddr, u8)> {
    let (ip, len) = c.split_once('/')?;
    let ip: std::net::IpAddr = ip.parse().ok()?;
    let len: u8 = len.parse().ok()?;

    let ok = match ip {
        std::net::IpAddr::V4(v) => {
            let o = v.octets();

            // 0/8 (this network), 240/4 (reserved) and 100.64/10 (carrier
            // NAT, used by overlay VPNs such as Tailscale) are left alone.
            let reserved = o[0] == 0 || o[0] >= 240 || (o[0] == 100 && (o[1] & 0xc0) == 64);
            (16..=30).contains(&len)
                && !v.is_loopback()
                && !v.is_link_local()
                && !v.is_multicast()
                && !v.is_unspecified()
                && !reserved
        }
        std::net::IpAddr::V6(v) => {
            (48..=124).contains(&len)
                && !v.is_loopback()
                && !v.is_multicast()
                && !v.is_unspecified()
                && (v.segments()[0] & 0xffc0) != 0xfe80
        }
    };

    ok.then_some((ip, len))
}

/// `ip` lies in `net`/`len` (same family).
#[must_use]
pub fn contains(net: std::net::IpAddr, len: u8, ip: std::net::IpAddr) -> bool {
    match (net, ip) {
        (std::net::IpAddr::V4(n), std::net::IpAddr::V4(i)) => {
            let mask = u32::MAX.checked_shl(32 - u32::from(len)).unwrap_or(0);
            (u32::from(n) & mask) == (u32::from(i) & mask)
        }
        (std::net::IpAddr::V6(n), std::net::IpAddr::V6(i)) => {
            let mask = u128::MAX.checked_shl(128 - u32::from(len)).unwrap_or(0);
            (u128::from(n) & mask) == (u128::from(i) & mask)
        }
        _ => false,
    }
}

/// Registry auth is base64url JSON, bounded.
fn auth_ok(a: Option<&String>) -> bool {
    a.is_none_or(|a| {
        a.len() <= 16 * 1024
            && a.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'=' | b'+' | b'/'))
    })
}

/// Forge's own networks (environment overlays) and Docker's.
#[must_use]
pub fn network_protected(name: &str) -> bool {
    PROTECTED_NETWORKS.contains(&name) || name.starts_with("forge-")
}

impl DockerOp {
    /// Stable name, for audit and logs.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::DiskUsage {} => "disk_usage",
            Self::Images {} => "images",
            Self::ImageInspect { .. } => "image_inspect",
            Self::ImageHistory { .. } => "image_history",
            Self::ImageRemove { .. } => "image_remove",
            Self::ImagePrune { .. } => "image_prune",
            Self::ImageTag { .. } => "image_tag",
            Self::ImagePull { .. } => "image_pull",
            Self::ImagePush { .. } => "image_push",
            Self::Volumes {} => "volumes",
            Self::VolumeInspect { .. } => "volume_inspect",
            Self::VolumeCreate { .. } => "volume_create",
            Self::VolumeRemove { .. } => "volume_remove",
            Self::VolumePrune {} => "volume_prune",
            Self::Networks {} => "networks",
            Self::NetworkInspect { .. } => "network_inspect",
            Self::NetworkCreate { .. } => "network_create",
            Self::NetworkRemove { .. } => "network_remove",
            Self::NetworkConnect { .. } => "network_connect",
            Self::NetworkDisconnect { .. } => "network_disconnect",
            Self::NetworkPrune {} => "network_prune",
            Self::Events { .. } => "events",
        }
    }

    /// Reads of one object's details (audited: they can show secrets).
    #[must_use]
    pub const fn is_inspect(&self) -> bool {
        matches!(
            self,
            Self::ImageInspect { .. }
                | Self::ImageHistory { .. }
                | Self::VolumeInspect { .. }
                | Self::NetworkInspect { .. }
        )
    }

    /// Reads change nothing on the node.
    #[must_use]
    pub const fn read_only(&self) -> bool {
        matches!(
            self,
            Self::DiskUsage {}
                | Self::Images {}
                | Self::ImageInspect { .. }
                | Self::ImageHistory { .. }
                | Self::Volumes {}
                | Self::VolumeInspect { .. }
                | Self::Networks {}
                | Self::NetworkInspect { .. }
                | Self::Events { .. }
        )
    }

    /// What the operation acts on.
    #[must_use]
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Images {}
            | Self::ImageInspect { .. }
            | Self::ImageHistory { .. }
            | Self::ImageRemove { .. }
            | Self::ImagePrune { .. }
            | Self::ImageTag { .. }
            | Self::ImagePull { .. }
            | Self::ImagePush { .. } => "image",
            Self::Volumes {}
            | Self::VolumeInspect { .. }
            | Self::VolumeCreate { .. }
            | Self::VolumeRemove { .. }
            | Self::VolumePrune {} => "volume",
            Self::Networks {}
            | Self::NetworkInspect { .. }
            | Self::NetworkCreate { .. }
            | Self::NetworkRemove { .. }
            | Self::NetworkConnect { .. }
            | Self::NetworkDisconnect { .. }
            | Self::NetworkPrune {} => "network",
            Self::DiskUsage {} | Self::Events { .. } => "system",
        }
    }

    /// Checks the operation before anything runs as root.
    pub fn validate(&self) -> Result<(), String> {
        let ok = match self {
            Self::DiskUsage {} | Self::Images {} | Self::Volumes {} | Self::Networks {} => true,
            Self::ImagePrune { .. } | Self::VolumePrune {} | Self::NetworkPrune {} => true,
            Self::ImageInspect { id } | Self::ImageHistory { id } | Self::ImageRemove { id, .. } => image_ok(id),
            Self::ImageTag { id, repo, tag } => {
                image_ok(id) && crate::apps::valid_image_ref(&format!("{repo}:{tag}")) && !tag.contains('/')
            }
            Self::ImagePull { image, registry_auth } | Self::ImagePush { image, registry_auth } => {
                crate::apps::valid_image_ref(image) && auth_ok(registry_auth.as_ref())
            }
            Self::VolumeInspect { name } | Self::VolumeRemove { name, .. } => name_ok(name),
            Self::VolumeCreate { name, labels, remote } => {
                if let Some(r) = remote {
                    r.validate()?;
                }

                name_ok(name) && labels_ok(labels)
            }
            Self::NetworkInspect { id } => name_ok(id),
            Self::NetworkRemove { id } => {
                if network_protected(id) {
                    return Err(format!("network `{id}` belongs to Docker or Forge and cannot be removed"));
                }

                name_ok(id)
            }
            Self::NetworkCreate { name, driver, subnet, gateway, attachable, labels, .. } => {
                if network_protected(name) {
                    return Err(format!("the network name `{name}` is reserved"));
                }

                let net = match subnet.as_deref() {
                    Some(c) => match self::subnet(c) {
                        Some(n) => Some(n),
                        None => {
                            return Err("the subnet is IPv4 /16 to /30 (or IPv6 /48 to /124), not loopback, link-local or multicast".into());
                        }
                    },
                    None => None,
                };

                let gateway_ok = match (gateway.as_deref(), net) {
                    (None, _) => true,
                    (Some(g), Some((n, len))) => g.parse().is_ok_and(|ip| contains(n, len, ip)),
                    (Some(_), None) => false,
                };

                name_ok(name) && labels_ok(labels) && gateway_ok && (!attachable || *driver == NetworkDriver::Overlay)
            }
            Self::NetworkConnect { network, container } | Self::NetworkDisconnect { network, container, .. } => {
                if network_protected(network) {
                    return Err(format!("network `{network}` is managed by Docker or Forge"));
                }

                name_ok(network) && name_ok(container)
            }
            Self::Events { since_secs } => *since_secs <= 86_400,
        };

        if ok { Ok(()) } else { Err(format!("invalid {} request", self.name())) }
    }
}
