//! Slots: two copies of a service side by side on one node, each with its own ports.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::apps::Runtime;

// ---- slots ------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    A,
    B,
}

impl Slot {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::A => "a",
            Self::B => "b",
        }
    }

    #[must_use]
    pub const fn other(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::A,
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "a" => Some(Self::A),
            "b" => Some(Self::B),
            _ => None,
        }
    }

    /// `""` for the unslotted instance.
    #[must_use]
    pub fn name(slot: Option<Self>) -> &'static str {
        slot.map_or("", Self::as_str)
    }
}

/// The host ports of a service's published ports, in the order of `ports`.
#[must_use]
pub fn published_host_ports(ports: &[String]) -> Vec<u16> {
    ports
        .iter()
        .filter_map(|p| {
            let body = p.split('/').next().unwrap_or(p);
            let parts: Vec<&str> = body.split(':').collect();
            match parts.as_slice() {
                [h, _] | [_, h, _] => h.parse().ok(),
                _ => None,
            }
        })
        .collect()
}

/// Rewrites `spec` to run in `slot` on `slot_ports` (one per published port,
/// or one for a native service's `listen_port`). Returns service port →
/// slot port, which the ingress uses to reach the slot. Probes of the
/// service's own ports are moved with it.
///
/// Entries that share a host port (one per address, or TCP and UDP) share a
/// slot port too, so each is reachable on the port the map gives.
pub fn into_slot(spec: &mut crate::AppSpec, slot: Slot, slot_ports: &[u16]) -> Result<BTreeMap<u16, u16>, String> {
    let mut map = BTreeMap::new();
    spec.slot = slot.as_str().to_owned();

    match spec.runtime {
        Runtime::Container => {
            if slot_ports.len() < spec.ports.len() {
                return Err("not enough slot ports".into());
            }

            let mut entries = Vec::with_capacity(spec.ports.len());

            for (p, slot_port) in spec.ports.iter().zip(slot_ports) {
                let (body, proto) = p.split_once('/').map_or((p.as_str(), None), |(b, pr)| (b, Some(pr)));
                let parts: Vec<&str> = body.split(':').collect();
                let (ip, host, ctr) = match parts.as_slice() {
                    [h, c] => (None, *h, *c),
                    [ip, h, c] => (Some(*ip), *h, *c),
                    _ => return Err(format!("invalid port mapping `{p}`")),
                };

                let host: u16 = host.parse().map_err(|_| format!("invalid port mapping `{p}`"))?;

                // The last entry's port wins: recorded slots already hold it.
                map.insert(host, *slot_port);
                entries.push((ip, host, ctr, proto));
            }

            let mut out = Vec::with_capacity(entries.len());

            for (ip, host, ctr, proto) in entries {
                let slot_port = map[&host];

                let mut m = match ip {
                    Some(ip) => format!("{ip}:{slot_port}:{ctr}"),
                    None => format!("{slot_port}:{ctr}"),
                };

                if let Some(pr) = proto {
                    m.push('/');
                    m.push_str(pr);
                }

                out.push(m);
            }

            spec.ports = out;
        }
        Runtime::Systemd => {
            if let Some(port) = spec.listen_port {
                let slot_port = *slot_ports.first().ok_or("no slot port")?;
                map.insert(port, slot_port);
                spec.listen_port = Some(slot_port);
                spec.env.retain(|(k, _)| k != "PORT");
                spec.env.push(("PORT".into(), slot_port.to_string()));
            }
        }
    }

    if let Some(h) = spec.health.as_mut() {
        retarget(h, &map);
    }

    Ok(map)
}

/// Moves HTTP and TCP probes of the workload from service ports to slot ports.
pub fn retarget(policy: &mut crate::health::HealthPolicy, map: &BTreeMap<u16, u16>) {
    use crate::health::Probe;

    for c in policy.startup.iter_mut().chain(policy.readiness.iter_mut()).chain(policy.liveness.iter_mut()) {
        match &mut c.probe {
            Probe::Http(h) if crate::health::workload_host(&h.host) => {
                if let Some(p) = map.get(&h.port) {
                    h.port = *p;
                }
            }
            Probe::Tcp(t) if crate::health::workload_host(&t.host) => {
                if let Some(p) = map.get(&t.port) {
                    t.port = *p;
                }
            }
            _ => {}
        }
    }
}
