//! Validation of a [`SwarmOp`] before a node runs it.

use std::net::IpAddr;

use super::*;

/// `<name>.v<N>` made by Forge.
fn docker_object_ok(n: &str) -> bool {
    n.rsplit_once(".v").is_some_and(|(name, v)| {
        crate::swarm_stack::object_name_ok(name) && !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())
    })
}

fn namespace_ok(ns: &str) -> bool {
    crate::stacks::valid_project(ns)
}

/// Swarm node ids are 25 lower-case letters and digits.
fn node_id_ok(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
}

/// `SWMTKN-1-<hash>-<secret>`: letters, digits and dashes.
fn token_ok(t: &str) -> bool {
    t.starts_with("SWMTKN-1-") && t.len() <= 256 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn remote_ok(a: &str) -> bool {
    a.parse::<std::net::SocketAddr>().is_ok()
}

fn cidr_ok(c: &str) -> bool {
    let Some((ip, len)) = c.split_once('/') else { return false };
    let Ok(ip) = ip.parse::<IpAddr>() else { return false };
    let max = if ip.is_ipv4() { 32 } else { 128 };

    len.parse::<u8>().is_ok_and(|n| (8..=max).contains(&n))
}

/// Label keys follow Docker's convention; values are printable and short.
fn label_ok(k: &str, v: &str) -> bool {
    (1..=128).contains(&k.len())
        && k.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b'/'))
        && v.len() <= 256
        && !v.chars().any(char::is_control)
}

/// An IP address other nodes can reach, or a network interface name.
fn addr_ok(a: Option<&str>) -> bool {
    let Some(a) = a else { return true };
    match a.parse::<IpAddr>() {
        Ok(ip) => !ip.is_unspecified() && !ip.is_multicast() && !ip.is_loopback(),
        Err(_) => {
            (1..=15).contains(&a.len())
                && a.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_'))
        }
    }
}

fn slot_checked(id: &str, slot: &str) -> Result<(), String> {
    id_checked(id)?;
    if crate::swarm_service::slot_ok(slot) { Ok(()) } else { Err("a slot is empty, `a` or `b`".into()) }
}

fn id_checked(id: &str) -> Result<(), String> {
    if crate::swarm_service::id_ok(id) { Ok(()) } else { Err("invalid Forge id".into()) }
}

impl SwarmOp {
    /// Checks the operation before anything runs as root.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Init { advertise_addr, port, default_addr_pool, .. } => {
                if !addr_ok(advertise_addr.as_deref()) {
                    return Err("the advertise address must be a reachable IP address or an interface name".into());
                }

                if *port < 1024 {
                    return Err("the swarm port must be 1024 or higher".into());
                }

                if default_addr_pool.len() > MAX_POOLS || !default_addr_pool.iter().all(|c| cidr_ok(c)) {
                    return Err("address pools must be CIDR ranges (at most 8)".into());
                }

                Ok(())
            }
            Self::Join { remote_addrs, join_token, advertise_addr } => {
                if remote_addrs.is_empty() || remote_addrs.len() > 7 || !remote_addrs.iter().all(|a| remote_ok(a)) {
                    return Err("managers must be 1 to 7 `ip:port` addresses".into());
                }

                if !token_ok(join_token) {
                    return Err("not a swarm join token".into());
                }

                if !addr_ok(advertise_addr.as_deref()) {
                    return Err("the advertise address must be a reachable IP address or an interface name".into());
                }

                Ok(())
            }
            Self::NodeUpdate { node_id, labels, role, availability } => {
                if !node_id_ok(node_id) {
                    return Err("invalid swarm node id".into());
                }

                if let Some(l) = labels
                    && (l.len() > MAX_LABELS || !l.iter().all(|(k, v)| label_ok(k, v)))
                {
                    return Err("labels: keys of letters, digits and . - _ /, at most 64".into());
                }

                if role.is_none() && availability.is_none() && labels.is_none() {
                    return Err("nothing to change".into());
                }

                Ok(())
            }
            Self::NodeRemove { node_id, .. } => {
                if node_id_ok(node_id) {
                    Ok(())
                } else {
                    Err("invalid swarm node id".into())
                }
            }
            Self::RotateTokens { worker, manager } => {
                if *worker || *manager {
                    Ok(())
                } else {
                    Err("choose the worker or manager token".into())
                }
            }
            Self::EnsureNetwork { environment_id: id } => id_checked(id),
            Self::ServiceStatus { service_id: id, slot }
            | Self::ServiceRestart { service_id: id, slot }
            | Self::ServiceRollback { service_id: id, slot }
            | Self::ServiceRemove { service_id: id, slot } => slot_checked(id, slot),
            Self::ServiceScale { service_id, slot, replicas } => {
                slot_checked(service_id, slot)?;
                if *replicas > 1000 { Err("at most 1000 replicas".into()) } else { Ok(()) }
            }
            Self::ServiceLogs { service_id, slot, tail } => {
                slot_checked(service_id, slot)?;
                if *tail > 10_000 { Err("at most 10000 log lines".into()) } else { Ok(()) }
            }
            Self::ServiceApply { def, registry_auth } => {
                if registry_auth.as_ref().is_some_and(|a| !a.valid()) {
                    return Err("invalid registry credentials".into());
                }

                def.validate()
            }
            Self::StackDeploy { part } => part.prepare().map(|_| ()),
            Self::StackServiceAction { namespace, service, action } => {
                if !namespace_ok(namespace) || !crate::stacks::valid_service_name(service) {
                    return Err("invalid stack or service name".into());
                }

                match action {
                    StackServiceAction::Scale { replicas } if *replicas > 1000 => Err("at most 1000 replicas".into()),
                    _ => Ok(()),
                }
            }
            Self::StackServiceLogs { namespace, service, tail } => {
                if !namespace_ok(namespace) || !crate::stacks::valid_service_name(service) {
                    return Err("invalid stack or service name".into());
                }

                if *tail > 10_000 { Err("at most 10000 log lines".into()) } else { Ok(()) }
            }
            Self::StackStatus { namespace } | Self::StackRemove { namespace } => {
                if namespace_ok(namespace) {
                    Ok(())
                } else {
                    Err("invalid stack namespace".into())
                }
            }
            Self::ObjectCreate { name, version, data, .. } => {
                if !crate::swarm_stack::object_name_ok(name) {
                    return Err("names use a-z, 0-9, `_` and `-` (up to 51)".into());
                }

                if *version == 0 {
                    return Err("versions start at 1".into());
                }

                let ok = data.0.len() <= crate::swarm_stack::MAX_OBJECT_BYTES * 4 / 3 + 4
                    && data.0.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
                if ok { Ok(()) } else { Err("the value must be base64 and at most 500 KiB".into()) }
            }
            Self::ObjectRemove { docker_name, .. } => {
                if docker_object_ok(docker_name) {
                    Ok(())
                } else {
                    Err("only versions Forge made can be removed".into())
                }
            }
            Self::Status {}
            | Self::Leave { .. }
            | Self::JoinTokens {}
            | Self::Nodes {}
            | Self::EnsureSharedNetwork {}
            | Self::TaskStats {}
            | Self::Networks {}
            | Self::Objects { .. } => Ok(()),
        }
    }
}
