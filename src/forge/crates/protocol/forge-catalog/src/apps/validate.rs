//! Limits and validators for app specs.

use super::*;

/// The App Store package that provides the container runtime.
pub const DOCKER_PACKAGE: &str = "docker";

/// Longest stop timeout of a container service, in seconds.
pub const MAX_STOP_TIMEOUT_SECS: u32 = 3600;

/// Actions on a service on a node. `prepare` creates a native app's
/// account and folder without deploying it, so code can be uploaded first.
pub const APP_ACTIONS: &[&str] =
    &["prepare", "deploy", "start", "stop", "restart", "status", "logs", "follow", "remove"];

/// Actions only rollouts send (#73): `probe` runs the copy's readiness
/// checks once and answers `{ready, checks}`; `retire` stops and removes one
/// copy (its container or unit, env file and launcher) and keeps the app's
/// account, folder and data.
pub const ROLLOUT_ACTIONS: &[&str] = &["probe", "retire"];

/// Name fragments that mark an environment variable as a secret. The
/// console's editor keeps the same list (`looksSecret` in
/// `service-editor/sections.ts`).
pub const SECRET_ENV_MARKERS: [&str; 8] =
    ["PASSWORD", "PASSWD", "PASSPHRASE", "SECRET", "TOKEN", "KEY", "PRIVATE", "CREDENTIAL"];

/// Whether a variable's name says it holds a secret, so it is stored sealed
/// unless the operator says otherwise: it contains one of
/// [`SECRET_ENV_MARKERS`], or it is `PASS` or ends with `_PASS`. One rule
/// for the console, the CLI and adoption.
#[must_use]
pub fn looks_secret_env(key: &str) -> bool {
    let k = key.to_ascii_uppercase();

    SECRET_ENV_MARKERS.iter().any(|m| k.contains(m)) || k == "PASS" || k.ends_with("_PASS")
}

/// Units whose stop from the console could cut off access to the node or
/// break it, so they are never adopted (prefixes end with `-` or `@`).
pub(crate) const NOT_ADOPTABLE: [&str; 14] = [
    "ssh",
    "sshd",
    "docker",
    "containerd",
    "dbus",
    "dbus-broker",
    "systemd-",
    "getty@",
    "serial-getty@",
    "networking",
    "NetworkManager",
    "wpa_supplicant",
    "cloud-init",
    "polkit",
];

/// A systemd service unit Forge may adopt (D-186): `name.service` or
/// `name@instance.service` with `[A-Za-z0-9:_.@-]`, at most 128 characters,
/// not one of Forge's own `forge-…` units, and not a unit the node needs to
/// stay reachable ([`NOT_ADOPTABLE`]).
#[must_use]
pub fn valid_adoptable_unit(u: &str) -> bool {
    let Some(stem) = u.strip_suffix(".service") else { return false };
    let critical = NOT_ADOPTABLE.iter().any(|c| if c.ends_with(['-', '@']) { stem.starts_with(c) } else { stem == *c });

    !stem.is_empty()
        && !critical
        && u.len() <= 128
        && !stem.starts_with("forge-")
        && !stem.starts_with(['-', '.', '@'])
        && stem.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '_' | '.' | '@' | '-'))
}

#[must_use]
pub fn valid_slug(s: &str, max: usize) -> bool {
    !s.is_empty()
        && s.len() <= max
        && s.as_bytes()[0].is_ascii_lowercase()
        && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !s.ends_with('-')
}

#[must_use]
pub fn valid_env_key(k: &str) -> bool {
    !k.is_empty()
        && k.len() <= 128
        && (k.as_bytes()[0].is_ascii_alphabetic() || k.starts_with('_'))
        && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

pub(crate) fn clean_text(s: &str, max: usize) -> bool {
    s.len() <= max && !s.contains(['\n', '\r', '\0'])
}

pub(crate) fn valid_abs_path(p: &str) -> bool {
    p.starts_with('/')
        && p.len() <= 512
        && !p.split('/').any(|c| c == "..")
        && clean_text(p, 512)
        && !p.contains([':', ' '])
}

pub(crate) fn valid_port_map(p: &str) -> bool {
    let (body, proto) = p.split_once('/').map_or((p, "tcp"), |(b, pr)| (b, pr));
    let parts: Vec<&str> = body.split(':').collect();
    let port = |s: &str| s.parse::<u16>().is_ok_and(|n| n > 0);

    matches!(proto, "tcp" | "udp")
        && match parts.as_slice() {
            [h, c] => port(h) && port(c),
            [ip, h, c] => (*ip == MESH_HOST || ip.parse::<std::net::IpAddr>().is_ok()) && port(h) && port(c),
            _ => false,
        }
}

/// `source:/container/path[:ro|rw]`, where the source is a host folder
/// (absolute) or a named Docker volume. Named volumes never touch a host
/// path, so only host folders go through the host-path policy.
pub(crate) fn valid_volume(v: &str) -> bool {
    let parts: Vec<&str> = v.split(':').collect();
    let (source, target) = match parts.as_slice() {
        [s, t] | [s, t, "ro" | "rw"] => (*s, *t),
        _ => return false,
    };

    let source_ok =
        if source.starts_with('/') { valid_abs_path(source) } else { crate::swarm_service::volume_name_ok(source) };

    source_ok && valid_abs_path(target)
}

/// The host folder a container volume binds, or `None` for a named volume.
#[must_use]
pub fn volume_host_path(v: &str) -> Option<&str> {
    v.split(':').next().filter(|s| s.starts_with('/'))
}

/// A container image reference: `registry/repo[:tag][@sha256:…]`.
#[must_use]
pub fn valid_image_ref(s: &str) -> bool {
    valid_image(s)
}

pub(crate) fn valid_image(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 255
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b':' | b'.' | b'_' | b'-' | b'@'))
}

/// 32-bit FNV-1a, hex: a short stable suffix for user names.
/// Longest Linux user name `useradd` accepts.
pub const APP_USER_MAX: usize = 32;

/// Where native apps live: `<APP_HOMES>/<ns>/<app>`.
pub const APP_HOMES: &str = "/srv/forge/apps";

/// An app's home folder.
#[must_use]
pub fn app_home(environment: &str, app: &str) -> String {
    format!("{APP_HOMES}/{environment}/{app}")
}

/// The GECOS comment that marks an app's own account as Forge's (D-081).
#[must_use]
pub fn app_user_mark(environment: &str, app: &str) -> String {
    format!("Orbyn Forge app {environment}/{app}")
}

/// Names for an app's own system account, in order of preference (D-081):
/// `<environment>-<app>` when it fits Linux's 32 characters, then the same
/// shortened with a hash suffix (too long, or taken by an account Forge did
/// not create).
#[must_use]
pub fn app_user_candidates(environment: &str, app: &str) -> Vec<String> {
    let readable = format!("{environment}-{app}");
    let short: String = readable.chars().take(APP_USER_MAX - 7).collect();
    let hashed = format!("{}-{}", short.trim_end_matches('-'), short_hash(&readable));
    if readable.len() <= APP_USER_MAX { vec![readable, hashed] } else { vec![hashed] }
}

pub(crate) fn short_hash(s: &str) -> String {
    let mut h: u32 = 0x811c_9dc5;

    for b in s.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }

    format!("{:06x}", h & 0x00ff_ffff)
}

impl AppSpec {
    /// The container runtime options, borrowed.
    #[must_use]
    pub fn options(&self) -> crate::container_opts::Options<'_> {
        crate::container_opts::Options {
            restart_policy: self.restart_policy,
            restart_max_attempts: self.restart_max_attempts,
            cap_add: &self.cap_add,
            cap_drop: &self.cap_drop,
            ulimits: &self.ulimits,
            tmpfs: &self.tmpfs,
            dns: &self.dns,
            sysctls: &self.sysctls,
            devices: &self.devices,
            init: self.init,
            networks: &self.networks,
        }
    }

    /// The restart policy in effect: `restart_policy`, or the older flag.
    #[must_use]
    pub fn effective_restart(&self) -> RestartPolicy {
        self.restart_policy.unwrap_or(if self.restart { RestartPolicy::UnlessStopped } else { RestartPolicy::No })
    }

    /// Validates everything the helper will write or run.
    pub fn validate(&self) -> Result<(), String> {
        if let Some(e) = self.health.as_ref().and_then(|h| h.validate().into_iter().next()) {
            return Err(format!("health.{}: {}", e.field, e.message));
        }

        if !matches!(self.slot.as_str(), "" | "a" | "b") {
            return Err("slot must be a or b".into());
        }

        if !self.adopted_container.is_empty()
            && (self.runtime != Runtime::Container || !valid_container_name(&self.adopted_container))
        {
            return Err("adopted_container must be a container name of a container service".into());
        }

        if self.log_files.len() > MAX_LOG_FILES {
            return Err(format!("log files: at most {MAX_LOG_FILES} patterns"));
        }

        if let Some(p) = self.log_files.iter().find(|p| !valid_log_file_pattern(p)) {
            return Err(format!("log file `{p}`: an absolute path, wildcards (* ?) only in the file name, no `..`"));
        }

        if !self.adopted_unit.is_empty()
            && (self.runtime != Runtime::Systemd || !valid_adoptable_unit(&self.adopted_unit))
        {
            return Err("adopted_unit must be a `.service` unit name of a systemd service, not a Forge unit".into());
        }

        if let Some(net) = &self.mesh_network {
            let ok = net.starts_with("forge-forge")
                && net.len() <= 64
                && net.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');

            if !ok || self.runtime != Runtime::Container {
                return Err("mesh_network must be a cluster container network of a container".into());
            }
        }

        if self.release.len() > 12 || !self.release.bytes().all(|b| b.is_ascii_digit()) {
            return Err("release must be a number".into());
        }

        if let Some(a) = &self.artifact {
            if self.runtime == Runtime::Container || !a.staged() {
                return Err("only native services and jobs fetch code (git or archive)".into());
            }

            if self.release.is_empty() {
                return Err("fetched code needs a release number".into());
            }

            a.validate()?;
        }

        if !valid_slug(&self.environment, 40) || !valid_slug(&self.name, 40) {
            return Err("environment and name must be lowercase letters, digits and dashes".into());
        }

        if self.env.len() > 500 {
            return Err("too many environment variables".into());
        }

        crate::secret_files::validate_files(&self.files)?;

        for (k, v) in &self.env {
            if !valid_env_key(k) {
                return Err(format!("invalid environment variable name `{k}`"));
            }

            if !clean_text(v, 32 * 1024) {
                return Err(format!("value of `{k}` may not contain line breaks"));
            }
        }

        for f in &self.env_files {
            if crate::find(f).is_none() {
                return Err(format!("unknown package env file `{f}`"));
            }
        }

        let mut seen = std::collections::HashSet::new();

        for d in &self.dependencies {
            let pkg = crate::find(&d.package).ok_or_else(|| format!("unknown runtime `{}`", d.package))?;
            if pkg.category != crate::Category::Runtimes {
                return Err(format!("`{}` is not a runtime", pkg.name));
            }

            if !seen.insert(d.package.as_str()) {
                return Err(format!("{} is listed twice", pkg.name));
            }

            crate::validate(&d.package, &d.version, "install", &d.params)?;
        }

        if self.dependencies.len() > 10 {
            return Err("at most 10 runtimes".into());
        }

        if self.cpu_millis > 256_000 || self.memory_mb > 1_048_576 {
            return Err("CPU or memory limit out of range".into());
        }

        let container_only = !self.entrypoint.is_empty()
            || !self.user.is_empty()
            || !self.hostname.is_empty()
            || !self.labels.is_empty()
            || !self.extra_hosts.is_empty()
            || self.healthcheck.is_some()
            || self.stop_timeout_secs > 0
            || self.read_only
            || self.log_max_mb > 0;

        let opts = self.options();
        opts.validate()?;

        if opts.container_only() && self.runtime != Runtime::Container {
            return Err(
                "capabilities, ulimits, tmpfs, DNS, sysctls, devices, init and networks apply to containers only"
                    .into(),
            );
        }

        if container_only && self.runtime != Runtime::Container {
            return Err("entrypoint, user, host name, labels, hosts, health check, stop timeout, read-only and log size apply to containers only".into());
        }

        if !clean_text(&self.entrypoint, 1024) {
            return Err("entrypoint may not contain line breaks".into());
        }

        let user_ok =
            self.user.len() <= 64 && self.user.bytes().all(|b| b.is_ascii_alphanumeric() || b"_-:.".contains(&b));

        if !self.user.is_empty() && !user_ok {
            return Err("user: a name, uid or uid:gid".into());
        }

        let host_ok =
            self.hostname.len() <= 63 && self.hostname.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-');

        if !self.hostname.is_empty() && !host_ok {
            return Err("host name: letters, digits and dashes".into());
        }

        if self.labels.len() > 50 {
            return Err("at most 50 labels".into());
        }

        for (k, v) in &self.labels {
            if k.is_empty()
                || k.len() > 128
                || k.starts_with("forge.")
                || !k.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-/".contains(&b))
            {
                return Err(format!("invalid label `{k}` (forge.* is reserved)"));
            }

            if !clean_text(v, 1024) {
                return Err(format!("label `{k}` may not contain line breaks"));
            }
        }

        for h in &self.extra_hosts {
            let ok = h.split_once(':').is_some_and(|(n, ip)| {
                !n.is_empty()
                    && n.len() <= 253
                    && n.bytes().all(|b| b.is_ascii_alphanumeric() || b".-".contains(&b))
                    && (ip.parse::<std::net::Ipv4Addr>().is_ok() || ip == HOST_GATEWAY)
            });

            if !ok {
                return Err(format!("invalid host entry `{h}` (name:ipv4 or name:{HOST_GATEWAY})"));
            }
        }

        if let Some(hc) = &self.healthcheck {
            if hc.command.trim().is_empty() || !clean_text(&hc.command, 1024) {
                return Err("health check: a single-line command is required".into());
            }

            if !(1..=3600).contains(&hc.interval_secs)
                || !(1..=600).contains(&hc.timeout_secs)
                || !(1..=20).contains(&hc.retries)
                || hc.start_period_secs > 3600
                || hc.start_interval_secs > 3600
            {
                return Err("health check timings out of range".into());
            }
        }

        if self.stop_timeout_secs > MAX_STOP_TIMEOUT_SECS || self.log_max_mb > 10_240 {
            return Err("stop timeout or log size out of range".into());
        }

        match (self.runtime, self.listen_port) {
            (_, Some(0)) => return Err("the port must be between 1 and 65535".into()),
            (Runtime::Container, Some(_)) => {
                return Err("a listening port applies to native services only (containers publish ports)".into());
            }
            _ => {}
        }

        match self.runtime {
            Runtime::Systemd => {
                // An adopted unit runs its own command (D-186).
                let needs_command = self.adopted_unit.is_empty();
                if (needs_command && self.command.trim().is_empty()) || !clean_text(&self.command, 4096) {
                    return Err("a single-line command is required".into());
                }

                if !self.working_dir.is_empty() && !valid_abs_path(&self.working_dir) {
                    return Err("working directory must be an absolute path".into());
                }

                if !self.image.is_empty() || !self.ports.is_empty() || !self.volumes.is_empty() {
                    return Err("image, ports and volumes apply to containers only".into());
                }
            }
            Runtime::Container => {
                if !valid_image(&self.image) {
                    return Err("a valid image reference is required".into());
                }

                if let Some(p) = self.ports.iter().find(|p| !valid_port_map(p)) {
                    return Err(format!("invalid port mapping `{p}`"));
                }

                if let Some(v) = self.volumes.iter().find(|v| !valid_volume(v)) {
                    return Err(format!(
                        "invalid volume `{v}` (use /host/path:/container/path[:ro] or volume-name:/container/path[:ro])"
                    ));
                }

                // Never the Docker socket, system paths or Forge's own
                // folders, except a read-only folder inside `/etc` (such as
                // certificates), which is privileged (see `privileged_mounts`).
                for v in &self.volumes {
                    let Some(host) = volume_host_path(v) else { continue };
                    let Some(why) = crate::stacks::protected_host_path(host) else { continue };
                    let read_only = v.ends_with(":ro");

                    if read_only && crate::stacks::read_only_system_mount_ok(host) {
                        continue;
                    }

                    let hint = if crate::stacks::read_only_system_mount_ok(host) {
                        "; mount it read-only (`:ro`), which needs an administrator with MFA to deploy"
                    } else {
                        "; copy what the service needs into its own folder or an approved file root, or use a compose stack"
                    };

                    return Err(format!("volume `{v}` is not allowed: {why}{hint}"));
                }

                if !self.command.is_empty() && !clean_text(&self.command, 4096) {
                    return Err("command may not contain line breaks".into());
                }
            }
        }

        Ok(())
    }
}
