//! Refusals before an operation runs: protected networks, Forge's own containers, volumes and images, and overlapping subnets.

use forge_catalog::docker_ops::network_protected;
use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};

use super::{enc, get};

/// A network checked against the protected set by its *name*, whatever the
/// caller used to name it.
pub(super) async fn unprotected_network(id: &str) -> AgentResult<Value> {
    let n = get(&format!("/networks/{}", enc(id))).await?;
    let name = n["Name"].as_str().unwrap_or_default();
    if network_protected(name) || n["Labels"]["forge.managed"] == "true" {
        return Err(AgentError::failed(format!("network `{name}` belongs to Docker or Forge")));
    }

    Ok(n)
}

/// Whether a container belongs to Forge (an app, a stack service or a
/// Swarm task): Forge's own labels.
pub(super) fn forge_container(c: &Value) -> bool {
    c["Labels"]
        .as_object()
        .or_else(|| c["Config"]["Labels"].as_object())
        .is_some_and(|l| l.keys().any(|k| k.starts_with("forge.")))
}

/// Refuses Forge's own containers for network changes.
pub(super) async fn foreign_container(name: &str) -> AgentResult<()> {
    let c = get(&format!("/containers/{}/json", enc(name))).await?;
    if forge_container(&c) {
        return Err(AgentError::failed(format!(
            "container `{name}` is managed by Forge; change its networks through its service"
        )));
    }

    Ok(())
}

/// Refuses Forge's volumes (labelled, or named in Forge's namespace).
pub(super) async fn foreign_volume(name: &str) -> AgentResult<()> {
    let v = get(&format!("/volumes/{}", enc(name))).await?;
    if v["Labels"]["forge.managed"] == "true" || name.starts_with("forge") {
        return Err(AgentError::failed(format!("volume `{name}` belongs to Forge")));
    }

    Ok(())
}

/// A forced remove of an image that Forge's containers use is refused: the
/// next restart or reschedule would fail.
pub(super) async fn image_unused_by_forge(id: &str) -> AgentResult<()> {
    let filter = enc(&json!({ "ancestor": [id] }).to_string());
    let users = get(&format!("/containers/json?all=1&filters={filter}")).await?;
    if users.as_array().is_some_and(|a| a.iter().any(forge_container)) {
        return Err(AgentError::failed(format!("image `{id}` is used by containers Forge manages")));
    }

    Ok(())
}

/// The node's IPv4 routes (`/proc/net/route`) as network and prefix length,
/// without the default route.
pub(super) fn ipv4_routes(text: &str) -> Vec<(std::net::IpAddr, u8)> {
    text.lines()
        .skip(1)
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let dest = u32::from_str_radix(f.get(1)?, 16).ok()?;
            let mask = u32::from_str_radix(f.get(7)?, 16).ok()?;
            (mask != 0).then(|| {
                (
                    std::net::IpAddr::V4(std::net::Ipv4Addr::from(u32::from_be(dest))),
                    u8::try_from(u32::from_be(mask).count_ones()).unwrap_or(32),
                )
            })
        })
        .collect()
}

/// A route: network and prefix length.
type Route = (std::net::IpAddr, u8);

/// The node's IPv6 routes (`/proc/net/ipv6_route`), without the default.
pub(super) fn ipv6_routes(text: &str) -> Vec<(std::net::IpAddr, u8)> {
    text.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split_whitespace().collect();
            let dest = u128::from_str_radix(f.first()?, 16).ok()?;
            let len = u8::from_str_radix(f.get(1)?, 16).ok()?;
            (len != 0).then(|| (std::net::IpAddr::V6(std::net::Ipv6Addr::from(dest)), len))
        })
        .collect()
}

/// Two networks overlap when either contains the other's start.
pub(super) fn overlaps(a: (std::net::IpAddr, u8), b: (std::net::IpAddr, u8)) -> bool {
    forge_catalog::docker_ops::contains(a.0, a.1, b.0) || forge_catalog::docker_ops::contains(b.0, b.1, a.0)
}

/// Refuses a subnet that overlaps a route of the node: the bridge would take
/// that traffic (the node's LAN, the fabric, the way to the control plane).
pub(super) async fn subnet_free(cidr: &str) -> AgentResult<()> {
    let Some(net) = forge_catalog::docker_ops::subnet(cidr) else { return Err(AgentError::invalid("invalid subnet")) };
    let (file, parse): (&str, fn(&str) -> Vec<Route>) =
        if net.0.is_ipv4() { ("/proc/net/route", ipv4_routes) } else { ("/proc/net/ipv6_route", ipv6_routes) };
    let text = tokio::fs::read_to_string(file)
        .await
        .map_err(|e| AgentError::failed(format!("reading the node's routes: {e}")))?;

    if let Some((ip, len)) = parse(&text).into_iter().find(|r| overlaps(*r, net)) {
        return Err(AgentError::failed(format!("{cidr} overlaps the node's route {ip}/{len}")));
    }

    Ok(())
}
