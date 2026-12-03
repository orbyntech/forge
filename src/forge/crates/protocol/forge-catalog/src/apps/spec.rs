//! The app spec, its runtime and dependencies, and the log forwarding settings.

use serde::{Deserialize, Serialize};

use super::*;

/// The variable that tells an app where to send its logs (D-142).
pub const LOG_URL_ENV: &str = "FORGE_LOG_URL";
/// `FORGE_LOG_URL` for apps on the host: the agent's loopback listener.
pub const LOG_URL_HOST: &str = "http://127.0.0.1:5341";
/// `FORGE_LOG_URL` for containers: the node through Docker's host gateway.
pub const LOG_URL_CONTAINER: &str = "http://forge-node:5341";
/// The host entry that makes `forge-node` the Docker host gateway.
pub const LOG_HOST_ENTRY: &str = "forge-node:host-gateway";

/// Docker's special address for the node itself in an extra host entry
/// (`db:host-gateway`): the bridge gateway, whatever its address.
pub const HOST_GATEWAY: &str = "host-gateway";

/// The variables that point an app's logging at the node's listener for a
/// listener URL (`LOG_URL_HOST` or `LOG_URL_CONTAINER`): `FORGE_LOG_URL`
/// for Seq/CLEF clients, and the OpenTelemetry logs exporter's endpoint and
/// protocol (OTLP/HTTP, protobuf), so OTel SDKs need only the ingest key in
/// `OTEL_EXPORTER_OTLP_HEADERS`. A value the app sets itself wins.
#[must_use]
pub fn log_env(url: &str) -> [(&'static str, String); 3] {
    [
        (LOG_URL_ENV, url.to_owned()),
        ("OTEL_EXPORTER_OTLP_LOGS_ENDPOINT", format!("{url}/v1/logs")),
        ("OTEL_EXPORTER_OTLP_LOGS_PROTOCOL", "http/protobuf".to_owned()),
    ]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Runtime {
    /// A native service: a systemd unit (or Forge's supervisor / a Windows service where there is no systemd).
    Systemd,
    Container,
}

impl Runtime {
    /// Parses the runtime name a service row stores (`systemd`, `container`).
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "systemd" => Some(Self::Systemd),
            "container" => Some(Self::Container),
            _ => None,
        }
    }

    /// A service instance's reported state in this runtime's own words:
    /// Docker's (`running`, `exited`, ...) for a container, systemd's
    /// (`active`, `inactive`, ...) for a native service. Older agents report a
    /// running container as `active`; every writer of an instance state goes
    /// through this so one service never shows both words.
    pub fn instance_state(self, reported: &str) -> String {
        let word = match (self, reported) {
            (Self::Container, "active") => "running",
            (Self::Container, "inactive") => "exited",
            (Self::Systemd, "running") => "active",
            _ => reported,
        };

        word.to_owned()
    }
}

/// Everything the node needs to run one service.
///
/// `Debug` prints environment keys but never their values: they include
/// resolved secrets.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSpec {
    pub environment: String,
    pub name: String,
    pub runtime: Runtime,
    /// Service / job: the command line (`exec`-ed by `/bin/sh`), arguments included.
    #[serde(default)]
    pub command: String,
    /// Service / job: working directory (default: the app directory).
    #[serde(default)]
    pub working_dir: String,
    /// Container: image reference.
    #[serde(default)]
    pub image: String,
    /// Container: `[ip:]host:container[/udp]` port mappings.
    #[serde(default)]
    pub ports: Vec<String>,
    /// Container: `host_path:container_path[:ro]` bind mounts.
    #[serde(default)]
    pub volumes: Vec<String>,
    /// Ordered environment variables (secrets already resolved).
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// App Store packages whose `/etc/forge/pkgs/<id>.env` is loaded first.
    #[serde(default)]
    pub env_files: Vec<String>,
    /// Restart when it exits (services, containers).
    #[serde(default = "yes")]
    pub restart: bool,
    /// App Store runtimes (Python, .NET, Java, Node.js, PHP, Go) the app needs
    /// on its node. Forge installs missing ones before deploying; their
    /// `/etc/forge/pkgs/<id>.env` is loaded like an `env_files` entry.
    #[serde(default)]
    pub dependencies: Vec<Dependency>,
    /// CPU limit in thousandths of a core (`1500` = 1.5 cores, `0` = none).
    #[serde(default)]
    pub cpu_millis: u32,
    /// Memory limit in MiB (`0` = none).
    #[serde(default)]
    pub memory_mb: u32,
    /// Container: entrypoint override (words separated by spaces).
    #[serde(default)]
    pub entrypoint: String,
    /// Container: user to run as (`name`, `uid` or `uid:gid`).
    #[serde(default)]
    pub user: String,
    /// Container: host name inside the container.
    #[serde(default)]
    pub hostname: String,
    /// Container: labels (`forge.*` is reserved).
    #[serde(default)]
    pub labels: Vec<(String, String)>,
    /// Container: extra `/etc/hosts` entries, `name:ipv4`.
    #[serde(default)]
    pub extra_hosts: Vec<String>,
    /// Container: health check.
    #[serde(default)]
    pub healthcheck: Option<HealthCheck>,
    /// Native service: the TCP port the app listens on, if any (D-085). Used by
    /// the default health check (TCP connect); not a published port.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listen_port: Option<u16>,
    /// Startup, readiness and liveness checks (D-085). Run by the node, not
    /// by Docker; independent of `healthcheck`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub health: Option<crate::health::HealthPolicy>,
    /// Container: seconds to wait for a graceful stop (`0` = Docker's default).
    #[serde(default)]
    pub stop_timeout_secs: u32,
    /// Container: read-only root filesystem.
    #[serde(default)]
    pub read_only: bool,
    /// Container: rotate the JSON log at this size in MiB (`0` = Docker's default).
    #[serde(default)]
    pub log_max_mb: u32,
    /// The copy this spec runs as (#73): `""` for the service's single
    /// instance, `a` or `b` for one of two side-by-side slots, each with its
    /// own container or unit, env file and launcher.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub slot: String,
    /// The release number this copy runs (a label; empty outside deployments).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub release: String,
    /// Native services and jobs (#73): code to fetch into
    /// `<home>/releases/<release>` before the copy starts (a pinned Git
    /// commit, or an archive checked by its SHA-256).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub artifact: Option<crate::deploy::ArtifactRef>,
    /// Container services in a Swarm cluster (D-154): replicas, placement,
    /// restart and update behaviour. Never sent to a node: Swarm clusters
    /// run the service through a manager.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub swarm: Option<crate::swarm_service::SwarmSettings>,
    /// Container: Docker name of the node's cluster container network to
    /// connect to (D-172). Set only for agents that
    /// report the `mesh_network` fact, because older ones refuse unknown
    /// fields.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mesh_network: Option<String>,
    /// Restart policy (`design/plans/service-orchestration.md` step 1). `None`
    /// keeps the older `restart` flag: `true` is `unless-stopped`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restart_policy: Option<RestartPolicy>,
    /// `on-failure` only: give up after this many restarts (`0` = no limit).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub restart_max_attempts: u32,
    /// Container: kernel capabilities to add (needs `stack.privileged`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cap_add: Vec<String>,
    /// Container: kernel capabilities to drop (`ALL` for every one).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cap_drop: Vec<String>,
    /// Container: resource limits.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ulimits: Vec<Ulimit>,
    /// Container: tmpfs mounts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tmpfs: Vec<Tmpfs>,
    /// Container: DNS servers.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dns: Vec<std::net::IpAddr>,
    /// Container: kernel parameters (needs `stack.privileged`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sysctls: Vec<(String, String)>,
    /// Container: host devices (needs `stack.privileged`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub devices: Vec<Device>,
    /// Container: run Docker's init as PID 1 (reaps zombies, forwards signals).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub init: bool,
    /// Container: existing Docker networks to connect to as well.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub networks: Vec<String>,
    /// Secret and config files with their values (D-179). Filled only in
    /// the deploy step and sent only to agents that report the
    /// `service_files` fact, because older ones refuse unknown fields.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<crate::secret_files::MountedFile>,
    /// Container: the running container this service was adopted from
    /// (D-180). Until the first deploy, start, stop, restart, status and
    /// logs act on it; a deploy creates the normal container and then
    /// removes it. Sent only to agents that report the `adopted_containers`
    /// fact, because older ones refuse unknown fields.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub adopted_container: String,
    /// systemd: an existing unit this service was adopted from (D-186), such
    /// as `postgresql.service` from the App Store. Forge only starts, stops,
    /// restarts, reads and checks it: it never deploys over it, and removing
    /// the service leaves the unit alone. Sent only to agents that report
    /// the `adopted_units` fact.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub adopted_unit: String,
    /// Log files the node's helper tails for this service (absolute paths;
    /// `*` and `?` in the last component). Only files inside the service's
    /// own folder or one of its bind-mount sources are read. Sent only to
    /// agents that report the `log_files` fact.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub log_files: Vec<String>,
}

/// Most log file patterns a service may list.
pub const MAX_LOG_FILES: usize = 16;

/// Whether `p` is a log file pattern Forge accepts: absolute, no `..`, no
/// wildcards before the last component, at most 512 characters.
#[must_use]
pub fn valid_log_file_pattern(p: &str) -> bool {
    let Some((dir, file)) = p.rsplit_once('/') else { return false };

    p.starts_with('/')
        && p.len() <= 512
        && !file.is_empty()
        && !p.split('/').any(|c| c == "..")
        && !dir.contains(['*', '?', '['])
        && !p.contains(['\n', '\r', '\0', '['])
}

#[allow(clippy::trivially_copy_pass_by_ref, reason = "serde's skip_serializing_if passes a reference")]
pub(crate) fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl std::fmt::Debug for AppSpec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Destructured, so a new field cannot be added without deciding here
        // whether it may be printed.
        let Self {
            environment,
            name,
            runtime,
            command,
            working_dir,
            image,
            ports,
            volumes,
            env,
            env_files,
            restart,
            dependencies,
            cpu_millis,
            memory_mb,
            entrypoint,
            user,
            hostname,
            labels,
            extra_hosts,
            healthcheck,
            listen_port,
            health,
            stop_timeout_secs,
            read_only,
            log_max_mb,
            slot,
            release,
            artifact,
            swarm,
            mesh_network,
            restart_policy,
            restart_max_attempts,
            cap_add,
            cap_drop,
            ulimits,
            tmpfs,
            dns,
            sysctls,
            devices,
            init,
            networks,
            files,
            adopted_container,
            adopted_unit,
            log_files,
        } = self;
        let env: Vec<String> = env.iter().map(|(k, _)| format!("{k}=***")).collect();

        f.debug_struct("AppSpec")
            .field("environment", environment)
            .field("name", name)
            .field("runtime", runtime)
            .field("command", command)
            .field("working_dir", working_dir)
            .field("image", image)
            .field("ports", ports)
            .field("volumes", volumes)
            .field("env", &env)
            .field("env_files", env_files)
            .field("restart", restart)
            .field("dependencies", dependencies)
            .field("cpu_millis", cpu_millis)
            .field("memory_mb", memory_mb)
            .field("entrypoint", entrypoint)
            .field("user", user)
            .field("hostname", hostname)
            .field("labels", labels)
            .field("extra_hosts", extra_hosts)
            .field("healthcheck", healthcheck)
            .field("listen_port", listen_port)
            .field("health", health)
            .field("stop_timeout_secs", stop_timeout_secs)
            .field("read_only", read_only)
            .field("log_max_mb", log_max_mb)
            .field("slot", slot)
            .field("release", release)
            // URLs may carry a signed query: the kind only.
            .field("artifact", &artifact.as_ref().map(crate::deploy::ArtifactRef::kind))
            .field("swarm", swarm)
            .field("mesh_network", mesh_network)
            .field("restart_policy", restart_policy)
            .field("restart_max_attempts", restart_max_attempts)
            .field("cap_add", cap_add)
            .field("cap_drop", cap_drop)
            .field("ulimits", ulimits)
            .field("tmpfs", tmpfs)
            .field("dns", dns)
            .field("sysctls", sysctls)
            .field("devices", devices)
            .field("init", init)
            .field("networks", networks)
            // `MountedFile`'s own Debug hides the values.
            .field("files", files)
            .field("adopted_container", adopted_container)
            .field("adopted_unit", adopted_unit)
            .field("log_files", log_files)
            .finish()
    }
}

/// A Docker container name: `[A-Za-z0-9][A-Za-z0-9_.-]{0,127}`.
#[must_use]
pub fn valid_container_name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}

/// An App Store runtime a service needs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Dependency {
    pub package: String,
    pub version: String,
    /// Package parameters, e.g. `.NET` `flavor = sdk`.
    #[serde(default)]
    pub params: std::collections::BTreeMap<String, String>,
}

/// Container health check (Docker `HEALTHCHECK`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HealthCheck {
    /// Shell command; exit 0 = healthy.
    pub command: String,
    #[serde(default = "thirty")]
    pub interval_secs: u32,
    #[serde(default = "five")]
    pub timeout_secs: u32,
    #[serde(default = "three")]
    pub retries: u32,
    #[serde(default)]
    pub start_period_secs: u32,
}

pub(crate) const fn thirty() -> u32 {
    30
}
pub(crate) const fn five() -> u32 {
    5
}
pub(crate) const fn three() -> u32 {
    3
}

/// Runtimes a service may depend on (App Store category "runtimes").
#[must_use]
pub fn runtime_packages() -> Vec<&'static crate::Package> {
    crate::CATALOG.iter().filter(|p| p.category == crate::Category::Runtimes).collect()
}

pub(crate) const fn yes() -> bool {
    true
}

/// Start of the error a node answers when its Docker Engine cannot be
/// reached (not installed, or stopped). The agent's result carries only text,
/// so this one definition is what the control plane recognises it by.
pub const DOCKER_UNAVAILABLE: &str = "Docker is not available on this node";
