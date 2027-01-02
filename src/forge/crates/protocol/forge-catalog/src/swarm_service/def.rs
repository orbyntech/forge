//! The [`ServiceDef`] a node turns into a Swarm service, and how it is built
//! from an [`AppSpec`].

use serde::{Deserialize, Serialize};

use super::*;
use crate::apps::{AppSpec, Runtime};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    Tcp,
    Udp,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PortDef {
    pub protocol: Protocol,
    pub target: u16,
    #[serde(default)]
    pub published: Option<u16>,
}

impl PortDef {
    /// The port people and ingress endpoints name: the published port, else
    /// the container's.
    #[must_use]
    pub fn service_port(&self) -> u16 {
        self.published.unwrap_or(self.target)
    }
}

/// A mount: a named Docker volume, or a host folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum MountDef {
    Volume { name: String, target: String, read_only: bool },
    Bind { source: String, target: String, read_only: bool },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthDef {
    pub command: String,
    pub interval_secs: u32,
    pub timeout_secs: u32,
    pub retries: u32,
    pub start_period_secs: u32,
    #[serde(default, skip_serializing_if = "crate::apps::is_zero")]
    pub start_interval_secs: u32,
}

/// Everything a node needs to create or update one Swarm service. A closed
/// set: the node builds Docker's `ServiceSpec` from it, so a command can ask
/// for nothing else (no privileges, capabilities, plugins, runtimes, other
/// networks or volume drivers).
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceDef {
    pub service_id: String,
    /// `""`, `a` or `b` (Blue-Green and Canary run two slots).
    #[serde(default)]
    pub slot: String,
    pub environment_id: String,
    /// Display names, for labels only.
    pub environment: String,
    pub service: String,
    pub image: String,
    /// Resolved environment (secrets included): never logged.
    pub env: Vec<(String, String)>,
    pub command: Vec<String>,
    pub args: Vec<String>,
    pub user: String,
    pub hostname: String,
    pub mounts: Vec<MountDef>,
    pub read_only: bool,
    pub stop_grace_secs: u32,
    pub healthcheck: Option<HealthDef>,
    pub cpu_millis: u32,
    pub memory_mb: u32,
    pub log_max_mb: u32,
    /// `name:ip` host entries.
    pub extra_hosts: Vec<String>,
    /// User labels (never `forge.*`).
    pub labels: Vec<(String, String)>,
    pub ports: Vec<PortDef>,
    pub settings: SwarmSettings,
    /// Secrets and configs, resolved to their Docker objects by the control
    /// plane (D-171).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<ObjectMount>,
}

impl std::fmt::Debug for ServiceDef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceDef")
            .field("service_id", &self.service_id)
            .field("environment_id", &self.environment_id)
            .field("image", &self.image)
            .field("env_keys", &self.env.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>())
            .field("mounts", &self.mounts)
            .field("ports", &self.ports)
            .field("settings", &self.settings)
            .finish_non_exhaustive()
    }
}

fn port(p: &str) -> Result<PortDef, String> {
    let (body, proto) = match p.rsplit_once('/') {
        Some((b, "tcp")) => (b, Protocol::Tcp),
        Some((b, "udp")) => (b, Protocol::Udp),
        Some(_) => return Err(format!("port `{p}`: protocol is tcp or udp")),
        None => (p, Protocol::Tcp),
    };

    let parts: Vec<&str> = body.split(':').collect();
    let (published, target) = match parts.as_slice() {
        [t] => (None, *t),
        [h, t] => (Some(*h), *t),
        [ip, h, t] if ip.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_unspecified()) => (Some(*h), *t),
        [ip, h, t] => {
            return Err(format!(
                "port `{p}`: Docker Swarm cannot publish on one address, so {h} would open on every address of its \
                 nodes; remove `{ip}:` to accept that, and use `{h}:{t}`"
            ));
        }
        _ => return Err(format!("port `{p}` is not `[ip:]host:container`")),
    };

    let target = target.parse().map_err(|_| format!("port `{p}`: bad container port"))?;
    let published = published.map(|h| h.parse().map_err(|_| format!("port `{p}`: bad host port"))).transpose()?;

    Ok(PortDef { protocol: proto, target, published })
}

fn mount(v: &str) -> Result<MountDef, String> {
    let parts: Vec<&str> = v.split(':').collect();
    let (source, target, read_only) = match parts.as_slice() {
        [s, t] | [s, t, "rw"] => (*s, *t, false),
        [s, t, "ro"] => (*s, *t, true),
        _ => return Err(format!("volume `{v}` is not `source:target[:ro]`")),
    };

    let (source, target) = (source.to_owned(), target.to_owned());

    Ok(if source.starts_with('/') {
        MountDef::Bind { source, target, read_only }
    } else {
        MountDef::Volume { name: source, target, read_only }
    })
}

pub(crate) fn volume_name_ok(n: &str) -> bool {
    (1..=64).contains(&n.len())
        && n.bytes().next().is_some_and(|b| b.is_ascii_alphanumeric())
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

pub(super) fn container_path_ok(t: &str) -> bool {
    crate::stacks::normalize_abs(t).is_some_and(|n| n != "/") && t.len() <= 1024 && !t.chars().any(char::is_control)
}

/// Builds the definition of `app` (a container service) for the swarm.
pub fn service_def(
    app: &AppSpec,
    settings: &SwarmSettings,
    service_id: &str,
    environment_id: &str,
) -> Result<ServiceDef, String> {
    if app.runtime != Runtime::Container {
        return Err("only container services run on Docker Swarm".into());
    }

    let (command, args) = match (app.entrypoint.trim(), app.command.trim()) {
        ("", "") => (Vec::new(), Vec::new()),
        ("", cmd) => (vec!["/bin/sh".to_owned(), "-c".to_owned(), cmd.to_owned()], Vec::new()),
        (ep, "") => (ep.split_whitespace().map(str::to_owned).collect(), Vec::new()),
        (ep, cmd) => (
            ep.split_whitespace().map(str::to_owned).collect(),
            vec!["/bin/sh".to_owned(), "-c".to_owned(), cmd.to_owned()],
        ),
    };

    let def = ServiceDef {
        service_id: service_id.to_owned(),
        slot: String::new(),
        environment_id: environment_id.to_owned(),
        environment: app.environment.clone(),
        service: app.name.clone(),
        image: app.image.trim().to_owned(),
        env: app.env.clone(),
        command,
        args,
        user: app.user.trim().to_owned(),
        hostname: app.hostname.trim().to_owned(),
        mounts: app.volumes.iter().map(|v| mount(v)).collect::<Result<_, _>>()?,
        read_only: app.read_only,
        stop_grace_secs: app.stop_timeout_secs,
        healthcheck: app.healthcheck.as_ref().map(|h| HealthDef {
            command: h.command.clone(),
            interval_secs: h.interval_secs,
            timeout_secs: h.timeout_secs,
            retries: h.retries,
            start_period_secs: h.start_period_secs,
            start_interval_secs: h.start_interval_secs,
        }),
        cpu_millis: app.cpu_millis,
        memory_mb: app.memory_mb,
        log_max_mb: app.log_max_mb,
        extra_hosts: app.extra_hosts.clone(),
        labels: app.labels.clone(),
        ports: app.ports.iter().map(|p| port(p)).collect::<Result<_, _>>()?,
        settings: settings.clone(),
        objects: Vec::new(),
    };
    def.validate()?;

    Ok(def)
}
