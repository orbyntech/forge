//! The operations the node helper runs, and mesh, DNS and log additions.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::*;

/// One node's part of a stack, as the helper receives it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackPart {
    pub environment: String,
    pub stack: String,
    /// Absolute directory on the node.
    pub dir: String,
    /// The compose tree for this node (not yet interpolated).
    pub compose: Value,
    /// `.env` variables (may hold secrets; written 0600).
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    pub policy: Policy,
    /// Address unmarked ports bind to.
    pub internal_ip: String,
    /// Docker name of the node's cluster container network, when every
    /// service not opted out must join it. `None`: no injection. Only set
    /// for agents that report the `mesh_network` fact, because older
    /// helpers refuse unknown fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_network: Option<String>,
    /// Resolvers for services on the cluster network (D-173). Only with `mesh_network`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dns: Option<StackDns>,
}

/// `dns`/`dns_search` written on every service attached to the cluster
/// network that sets no `dns` itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StackDns {
    /// The node's forge-dns first, then the server host's.
    pub servers: Vec<std::net::Ipv4Addr>,
    /// Search domains, most specific first. Empty: the node derives them
    /// from the zone of its `names.json`.
    #[serde(default)]
    pub search: Vec<String>,
}

impl StackPart {
    #[must_use]
    pub fn project(&self) -> String {
        project_name(&self.environment, &self.stack)
    }

    /// Re-checks names, directory and policy; returns the tree to write (ports bound).
    pub fn prepare(&self) -> Result<(Value, Vec<PublishedPort>), String> {
        if !valid_stack_name(&self.environment) || !valid_stack_name(&self.stack) {
            return Err("invalid environment or stack name".into());
        }

        let dir = normalize_abs(&self.dir).ok_or("the stack folder must be an absolute path without `..`")?;
        if dir != self.policy.stack_dir {
            return Err("the stack folder does not match the policy".into());
        }

        let default = default_dir(&self.environment, &self.stack);
        if dir != default && !self.policy.bind_roots.iter().filter_map(|b| normalize_abs(b)).any(|b| within(&dir, &b)) {
            return Err("the stack folder must be inside an approved file root".into());
        }

        if is_system_path(&dir) {
            return Err("the stack folder cannot be a system folder".into());
        }

        if self.env.keys().any(|k| {
            let u = k.to_ascii_uppercase();
            u.starts_with("COMPOSE_") || u.starts_with("DOCKER_")
        }) {
            return Err("COMPOSE_* and DOCKER_* variables are not allowed in .env".into());
        }

        let ip: std::net::IpAddr = self.internal_ip.parse().map_err(|_| "invalid internal address")?;

        // The written file is the interpolated, checked tree with `$`
        // escaped, so Compose runs exactly what was checked. Errors go back
        // to the control plane (job errors), so `.env` values are redacted.
        let hide = |e: String| redact(&e, &self.env);
        let mut tree = interpolate(&self.compose, &self.env).map_err(hide)?;
        let mut report = check(&tree, &self.policy);
        report.ensure(self.policy.allow_privileged).map_err(hide)?;
        let ports = bind_ports(&mut tree, &ip.to_string(), &mut report);
        report.ensure(self.policy.allow_privileged).map_err(hide)?;
        check_mesh_refs(&tree, self.mesh_network.as_deref())?;
        add_log_url(&mut tree);

        if let Some(net) = &self.mesh_network {
            add_mesh_network(&mut tree, net);

            if let Some(dns) = &self.dns {
                add_dns(&mut tree, dns);
            }
        }

        Ok((escape_dollars(&tree), ports))
    }
}

/// Compose key of the cluster container network in a stack part. Reserved:
/// a stack that defines it is refused.
pub const MESH_NETWORK_KEY: &str = "forge-mesh";

/// Prefix of every cluster container network's Docker name
/// (`fabric::network_name` of a `forge…` interface).
pub(crate) const MESH_NETWORK_PREFIX: &str = "forge-forge";

/// Refuses a network whose Docker name is a cluster container network
/// unless it is this part's own (`mesh`): a stack cannot join another
/// cluster's network, or this one where the server did not put it.
pub(crate) fn check_mesh_refs(tree: &Value, mesh: Option<&str>) -> Result<(), String> {
    for (key, v) in tree.get("networks").and_then(Value::as_object).into_iter().flatten() {
        let Some(name) = docker_network_name(key, v) else { continue };

        if name.starts_with(MESH_NETWORK_PREFIX) && Some(name) != mesh {
            return Err(format!("network `{key}` uses the cluster network `{name}`, which this node does not offer"));
        }
    }

    Ok(())
}

/// Whether `x-forge.mesh` is explicitly `false` on `v` (a service or the
/// top level). Absent or anything else keeps the default, `true`.
pub(crate) fn mesh_off(v: &Value) -> bool {
    v.pointer("/x-forge/mesh") == Some(&Value::Bool(false))
}

/// Gateway priority of the cluster network attachment. Docker picks a
/// container's default gateway by the highest `gw_priority`, then by network
/// name, and publishes ports only on that gateway's network. The routed
/// cluster network has no NAT, so as the gateway it would drop every
/// published port; below the default 0, the stack's own network wins. A
/// service whose own network is set lower still gets one below that.
pub const MESH_GW_PRIORITY: i64 = -1;

/// Attaches every service to the node's cluster container network
/// `docker_name` under the reserved key [`MESH_NETWORK_KEY`], in addition to
/// its own networks, with [`MESH_GW_PRIORITY`] so the service's own network
/// stays its gateway. A list of networks becomes the equivalent map. Skipped
/// for a service with any `network_mode` or `x-forge.mesh: false`, and for
/// the whole stack with a top-level `x-forge.mesh: false`. Declares the
/// network as external only when a service was attached.
pub fn add_mesh_network(tree: &mut Value, docker_name: &str) {
    if mesh_off(tree) {
        return;
    }

    let Some(services) = tree.get_mut("services").and_then(Value::as_object_mut) else { return };
    let mut attached = false;

    for svc in services.values_mut() {
        if svc.get("network_mode").is_some() || mesh_off(svc) {
            continue;
        }

        let Some(m) = svc.as_object_mut() else { continue };

        let nets = m.entry("networks").or_insert_with(|| json!(["default"]));

        // The short list form takes no attachment options: name each
        // network as a key with no options instead.
        if let Value::Array(list) = nets {
            let Some(names) = list.iter().map(|n| n.as_str().map(|s| (s.to_owned(), json!({})))).collect() else {
                continue;
            };

            *nets = Value::Object(names);
        }

        let Value::Object(map) = nets else { continue };
        let entry = map.entry(MESH_NETWORK_KEY).or_insert(Value::Null);

        if !entry.is_object() {
            *entry = json!({});
        }

        // Below every other network of the service, even one the user set
        // to a negative priority, so it never becomes the gateway.
        let lowest = map
            .iter()
            .filter(|(k, _)| k.as_str() != MESH_NETWORK_KEY)
            .filter_map(|(_, v)| v.get("gw_priority").and_then(Value::as_i64))
            .min()
            .unwrap_or(0);
        let priority = MESH_GW_PRIORITY.min(lowest.saturating_sub(1));

        if let Some(opts) = map.get_mut(MESH_NETWORK_KEY).and_then(Value::as_object_mut) {
            opts.insert("gw_priority".into(), json!(priority));
        }

        attached = true;
    }

    if !attached {
        return;
    }

    let Some(top) = tree.as_object_mut() else { return };

    if let Value::Object(nets) = top.entry("networks").or_insert_with(|| json!({})) {
        nets.entry(MESH_NETWORK_KEY).or_insert_with(|| json!({ "external": true, "name": docker_name }));
    }
}

/// Writes `dns` and `dns_search` on every service attached to the cluster
/// network (see [`add_mesh_network`]) that sets no `dns` itself. Docker's
/// embedded resolver forwards to these in order.
pub fn add_dns(tree: &mut Value, dns: &StackDns) {
    if dns.servers.is_empty() {
        return;
    }

    let Some(services) = tree.get_mut("services").and_then(Value::as_object_mut) else { return };

    for svc in services.values_mut().filter_map(Value::as_object_mut) {
        let attached = match svc.get("networks") {
            Some(Value::Array(l)) => l.iter().any(|n| n.as_str() == Some(MESH_NETWORK_KEY)),
            Some(Value::Object(m)) => m.contains_key(MESH_NETWORK_KEY),
            _ => false,
        };

        if !attached || svc.contains_key("dns") {
            continue;
        }

        svc.insert("dns".into(), json!(dns.servers.iter().map(ToString::to_string).collect::<Vec<_>>()));

        if !dns.search.is_empty() && !svc.contains_key("dns_search") {
            svc.insert("dns_search".into(), json!(dns.search));
        }
    }
}

/// Gives every service of a stack the node's log listener (D-142), like a
/// single container: `FORGE_LOG_URL` in its `environment` and a
/// `forge-node:host-gateway` host entry. A value the stack sets for either
/// wins. With `network_mode: host` the URL is the loopback listener and no
/// host entry is added; a service sharing another's network
/// (`service:`/`container:`) cannot take host entries and gets only the
/// URL; `network_mode: none` gets neither.
pub fn add_log_url(tree: &mut Value) {
    use crate::apps::{LOG_HOST_ENTRY, LOG_URL_CONTAINER, LOG_URL_HOST};
    let Some(services) = tree.get_mut("services").and_then(Value::as_object_mut) else { return };

    for svc in services.values_mut().filter_map(Value::as_object_mut) {
        let mode = svc.get("network_mode").and_then(Value::as_str).unwrap_or_default().to_owned();
        let (url, hosts) = match mode.as_str() {
            "none" => continue,
            "host" => (LOG_URL_HOST, false),
            m if m.starts_with("service:") || m.starts_with("container:") => (LOG_URL_CONTAINER, false),
            _ => (LOG_URL_CONTAINER, true),
        };

        let vars = crate::apps::log_env(url);

        match svc.entry("environment").or_insert_with(|| Value::Object(Map::new())) {
            Value::Object(env) => {
                for (k, v) in vars {
                    env.entry(k).or_insert_with(|| Value::String(v));
                }
            }
            Value::Array(env) => {
                for (k, v) in vars {
                    let set = env.iter().filter_map(Value::as_str).any(|e| e.split('=').next() == Some(k));
                    if !set {
                        env.push(Value::String(format!("{k}={v}")));
                    }
                }
            }
            _ => {}
        }

        if !hosts {
            continue;
        }

        let (name, target) = LOG_HOST_ENTRY.split_once(':').unwrap_or((LOG_HOST_ENTRY, ""));

        match svc.entry("extra_hosts").or_insert_with(|| Value::Array(Vec::new())) {
            Value::Array(h) => {
                let set = h.iter().filter_map(Value::as_str).any(|e| e.split([':', '=']).next() == Some(name));
                if !set {
                    h.push(Value::String(LOG_HOST_ENTRY.to_owned()));
                }
            }
            Value::Object(h) => {
                h.entry(name).or_insert_with(|| Value::String(target.to_owned()));
            }
            _ => {}
        }
    }
}

/// Doubles every `$` so Compose does not interpolate again.
#[must_use]
pub fn escape_dollars(v: &Value) -> Value {
    match v {
        Value::String(s) => Value::String(s.replace('$', "$$")),
        Value::Array(a) => Value::Array(a.iter().map(escape_dollars).collect()),
        Value::Object(m) => Value::Object(m.iter().map(|(k, v)| (k.clone(), escape_dollars(v))).collect()),
        other => other.clone(),
    }
}

/// Most registry credentials one stack command carries.
pub const MAX_REGISTRY_AUTHS: usize = 32;

pub(crate) fn check_auths(auths: &[crate::swarm::RegistryAuth]) -> Result<(), String> {
    if auths.len() > MAX_REGISTRY_AUTHS || !auths.iter().all(crate::swarm::RegistryAuth::valid) {
        return Err("invalid registry credentials".into());
    }

    Ok(())
}

/// Operations of the node helper on stacks (`docker compose`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum StackOp {
    /// Write `compose.yaml` and `.env`, pull images and start `services`
    /// (all when empty) with `up -d --no-build`; returns `ps`.
    Deploy {
        part: Box<StackPart>,
        #[serde(default)]
        services: Vec<String>,
        /// Pull images before starting (`--pull always` otherwise `missing`).
        #[serde(default)]
        pull: bool,
        /// Credentials of the Forge registries serving the part's images
        /// (one per registry, Docker's `X-Registry-Auth` form). The helper
        /// writes them to a private, temporary `DOCKER_CONFIG` for this
        /// command only. Omitted when empty, for older helpers.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        registry_auths: Vec<crate::swarm::RegistryAuth>,
    },
    /// `docker compose ps --all --format json`.
    Ps { project: String, dir: String },
    /// `start`, `stop`, `restart` or `pull` for `services` (all when empty).
    Service {
        project: String,
        dir: String,
        action: String,
        #[serde(default)]
        services: Vec<String>,
        /// Registry credentials for `pull`, as in `Deploy`.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        registry_auths: Vec<crate::swarm::RegistryAuth>,
    },
    /// `docker compose down` (`--volumes` when `volumes`), then remove the folder's files.
    Down {
        project: String,
        dir: String,
        #[serde(default)]
        volumes: bool,
    },
    /// Last lines of a service's logs.
    Logs {
        project: String,
        dir: String,
        service: String,
        #[serde(default)]
        tail: u32,
    },
}

impl StackOp {
    pub fn validate(&self) -> Result<(), String> {
        let check_dir = |dir: &str| -> Result<(), String> {
            let d = normalize_abs(dir).ok_or("invalid stack folder")?;
            if is_system_path(&d) { Err("invalid stack folder".into()) } else { Ok(()) }
        };
        let check_services = |s: &[String]| -> Result<(), String> {
            if s.len() > MAX_SERVICES || !s.iter().all(|x| valid_service_name(x)) {
                return Err("invalid service names".into());
            }

            Ok(())
        };

        match self {
            Self::Deploy { part, services, registry_auths, .. } => {
                check_auths(registry_auths)?;
                check_services(services)?;
                check_dir(&part.dir)?;
                part.prepare().map(|_| ())
            }
            Self::Ps { project, dir } | Self::Down { project, dir, .. } => {
                if !valid_project(project) {
                    return Err("invalid project name".into());
                }

                check_dir(dir)
            }
            Self::Service { project, dir, action, services, registry_auths } => {
                check_auths(registry_auths)?;

                if !valid_project(project) {
                    return Err("invalid project name".into());
                }

                if !matches!(action.as_str(), "start" | "stop" | "restart" | "pull") {
                    return Err(format!("unknown stack action `{action}`"));
                }

                check_services(services)?;
                check_dir(dir)
            }
            Self::Logs { project, dir, service, .. } => {
                if !valid_project(project) || !valid_service_name(service) {
                    return Err("invalid project or service name".into());
                }

                check_dir(dir)
            }
        }
    }
}
