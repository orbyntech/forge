//! The compose security policy: allowed keys, services and volumes.

use std::collections::BTreeSet;

use serde_json::Value;

use super::*;

/// Service keys that can never be used.
pub(crate) const BLOCKED_KEYS: &[(&str, &str)] = &[
    ("build", "images only: `build:` is not supported"),
    ("extends", "`extends` reads other files and is not supported"),
];

/// Labels by which the node tells a service's own container from others
/// (D-296). `forge.app` alone is not one: it attributes logs.
const FORGE_LABELS: &[&str] = &["forge.slot", "forge.release"];

/// Service keys of the Compose specification Forge accepts (plus `x-*`).
/// Anything else is refused, so a new Compose feature that reaches the host
/// is never let through by default. Some of these are checked further.
pub(crate) const SERVICE_KEYS: &[&str] = &[
    "annotations",
    "attach",
    "blkio_config",
    "build",
    "cap_add",
    "cap_drop",
    "cgroup",
    "cgroup_parent",
    "command",
    "configs",
    "container_name",
    "cpu_count",
    "cpu_percent",
    "cpu_period",
    "cpu_quota",
    "cpu_rt_period",
    "cpu_rt_runtime",
    "cpu_shares",
    "cpus",
    "cpuset",
    "depends_on",
    "deploy",
    "develop",
    "device_cgroup_rules",
    "devices",
    "dns",
    "dns_opt",
    "dns_search",
    "domainname",
    "entrypoint",
    "env_file",
    "environment",
    "expose",
    "extends",
    "external_links",
    "extra_hosts",
    "gpus",
    "group_add",
    "healthcheck",
    "hostname",
    "image",
    "init",
    "ipc",
    "label_file",
    "labels",
    "links",
    "logging",
    "mac_address",
    "mem_limit",
    "mem_reservation",
    "mem_swappiness",
    "memswap_limit",
    "network_mode",
    "networks",
    "oom_kill_disable",
    "oom_score_adj",
    "pid",
    "pids_limit",
    "platform",
    "ports",
    "post_start",
    "pre_stop",
    "privileged",
    "profiles",
    "pull_policy",
    "read_only",
    "restart",
    "runtime",
    "scale",
    "secrets",
    "security_opt",
    "shm_size",
    "stdin_open",
    "stop_grace_period",
    "stop_signal",
    "storage_opt",
    "sysctls",
    "tmpfs",
    "tty",
    "ulimits",
    "use_api_socket",
    "user",
    "userns_mode",
    "uts",
    "volumes",
    "volumes_from",
    "working_dir",
];

/// Top-level keys allowed in a compose file (plus `x-*` extensions).
pub(crate) const TOP_KEYS: &[&str] = &["version", "name", "services", "networks", "volumes", "configs", "secrets"];

/// Checks an (interpolated) compose tree against the policy.
#[must_use]
pub fn check(tree: &Value, p: &Policy) -> Report {
    let mut r = Report::default();

    let Some(top) = tree.as_object() else {
        r.push("", Severity::Blocked, "the compose file must be a mapping");
        return r;
    };

    for k in top.keys() {
        if k == "include" {
            r.push("", Severity::Blocked, "`include` reads other files and is not supported");
        } else if !TOP_KEYS.contains(&k.as_str()) && !k.starts_with("x-") {
            r.push("", Severity::Blocked, format!("unknown top-level key `{k}`"));
        }
    }

    let services = top.get("services").and_then(Value::as_object);
    match services {
        None => r.push("", Severity::Blocked, "the compose file has no services"),
        Some(s) if s.is_empty() => r.push("", Severity::Blocked, "the compose file has no services"),
        Some(s) if s.len() > MAX_SERVICES => {
            r.push("", Severity::Blocked, format!("more than {MAX_SERVICES} services"));
        }
        Some(s) => {
            let names: BTreeSet<&str> = s.keys().map(String::as_str).collect();

            for (name, svc) in s {
                check_service(&mut r, name, svc, p, &names);
            }
        }
    }

    for (name, v) in top.get("volumes").and_then(Value::as_object).into_iter().flatten() {
        let opts = v.get("driver_opts");
        let device = opts.and_then(|o| o.get("device")).and_then(Value::as_str);
        let bind = opts.and_then(|o| o.get("o")).and_then(Value::as_str).is_some_and(|o| o.contains("bind"));

        match device {
            Some(d) if bind || d.starts_with('/') => {
                check_host_path(&mut r, "", &format!("volume `{name}` device"), d, p)
            }
            Some(d) => r.push("", Severity::Privileged, format!("volume `{name}` mounts device `{d}`")),
            None => {}
        }
    }

    for (name, v) in top.get("networks").and_then(Value::as_object).into_iter().flatten() {
        if name == MESH_NETWORK_KEY {
            r.push("", Severity::Blocked, format!("the network key `{MESH_NETWORK_KEY}` is reserved"));
        }

        if v.get("driver").and_then(Value::as_str) == Some("host") || docker_network_name(name, v) == Some("host") {
            r.push("", Severity::Privileged, format!("network `{name}` uses the host network"));
        }
    }

    for section in ["configs", "secrets"] {
        for (name, v) in top.get(section).and_then(Value::as_object).into_iter().flatten() {
            if let Some(f) = v.get("file").and_then(Value::as_str) {
                check_host_path(&mut r, "", &format!("{section} `{name}` file"), f, p);
            }
        }
    }

    if let Some(dir) = normalize_abs(&p.stack_dir)
        && is_system_path(&dir)
    {
        r.push("", Severity::Blocked, format!("the stack folder `{dir}` is a system folder"));
    }

    check_nesting(&mut r, tree, p);

    r
}

/// The Docker name of a top-level network when it is fixed (`name:`, or
/// the key of an `external` network); `None` for project networks.
pub(crate) fn docker_network_name<'a>(key: &'a str, v: &'a Value) -> Option<&'a str> {
    if let Some(n) = v.get("name").and_then(Value::as_str) {
        return Some(n);
    }

    match v.get("external") {
        Some(Value::Object(m)) => Some(m.get("name").and_then(Value::as_str).unwrap_or(key)),
        e if truthy(e) => Some(key),
        _ => None,
    }
}

/// Paths that pass through a read-write bind mount can be redirected by a
/// container (it replaces a folder with a link), and Docker resolves bind
/// sources again at every container start. So no bind source and no file
/// Compose reads may lie inside another writable bind of the stack, and no
/// writable bind may contain the stack folder (`compose.yaml`, `.env`).
pub(crate) fn check_nesting(r: &mut Report, tree: &Value, p: &Policy) {
    let all = binds(tree, &p.stack_dir);

    // A writable bind of a system path already needs `stack.privileged` and
    // hands over the host; nesting under it adds nothing.
    let writable: Vec<&Bind> = all.iter().filter(|b| b.writable && !is_system_path(&b.path)).collect();
    let mut seen = BTreeSet::new();

    for b in &all {
        if let Some(w) = writable.iter().find(|w| w.path != b.path && within(&b.path, &w.path))
            && seen.insert(b.path.clone())
        {
            r.push(
                &b.service,
                Severity::Blocked,
                format!(
                    "bind mount `{}` lies inside the read-write bind mount `{}`; mount a separate folder",
                    b.path, w.path
                ),
            );
        }
    }

    for f in host_files(tree, &p.stack_dir) {
        if let Some(w) = writable.iter().find(|w| within(&f, &w.path)) {
            r.push(
                &w.service,
                Severity::Blocked,
                format!("`{f}` is read by Compose but lies inside the read-write bind mount `{}`", w.path),
            );
        }
    }

    if let Some(dir) = normalize_abs(&p.stack_dir) {
        for w in writable.iter().filter(|w| within(&dir, &w.path)) {
            r.push(
                &w.service,
                Severity::Blocked,
                format!(
                    "the read-write bind mount `{}` contains the stack folder (compose.yaml, .env); mount it read-only (`:ro`) or mount a subfolder",
                    w.path
                ),
            );
        }
    }
}

pub(crate) fn truthy(v: Option<&Value>) -> bool {
    match v {
        Some(Value::Bool(b)) => *b,
        Some(Value::String(s)) => matches!(s.to_ascii_lowercase().as_str(), "true" | "yes" | "on" | "1"),
        Some(Value::Number(n)) => n.as_i64() != Some(0),
        _ => false,
    }
}

pub(crate) fn strings(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn check_service(r: &mut Report, name: &str, svc: &Value, p: &Policy, stack_services: &BTreeSet<&str>) {
    if !valid_service_name(name) {
        r.push(name, Severity::Blocked, "service names use letters, digits, `.`, `_` and `-`");
    }

    let Some(s) = svc.as_object() else {
        r.push(name, Severity::Blocked, "a service must be a mapping");
        return;
    };

    for (k, why) in BLOCKED_KEYS {
        if s.contains_key(*k) {
            r.push(name, Severity::Blocked, *why);
        }
    }

    if s.contains_key("provider") {
        r.push(name, Severity::Blocked, "`provider` runs a program on the node and is not supported");
    }

    for k in s.keys() {
        if !SERVICE_KEYS.contains(&k.as_str()) && !k.starts_with("x-") && k != "provider" {
            r.push(name, Severity::Blocked, format!("unknown service key `{k}`"));
        }
    }

    if s.get("image").and_then(Value::as_str).is_none_or(str::is_empty) {
        r.push(name, Severity::Blocked, "every service needs an `image`");
    }

    if truthy(s.get("privileged")) {
        r.push(name, Severity::Privileged, "`privileged: true` gives the container full control of the node");
    }

    for hook in ["post_start", "pre_stop"] {
        let hooks = match s.get(hook) {
            Some(Value::Array(a)) => a.iter().collect(),
            Some(v @ Value::Object(_)) => vec![v],
            _ => Vec::new(),
        };

        if hooks.iter().any(|h| truthy(h.get("privileged"))) {
            r.push(name, Severity::Privileged, format!("`{hook}` runs a command with `privileged: true`"));
        }
    }

    if truthy(s.get("use_api_socket")) {
        r.push(name, Severity::Privileged, "`use_api_socket` gives the container control of Docker on the node");
    }

    // `service:<name>` must name a service of this stack (on this node).
    let outside = |m: &str| m.strip_prefix("service:").is_some_and(|x| !stack_services.contains(x));

    for key in ["pid", "ipc", "uts", "userns_mode", "cgroup", "network_mode"] {
        match s.get(key).and_then(Value::as_str) {
            Some("host") if key == "network_mode" => {
                r.push(name, Severity::Privileged, "`network_mode: host` puts the container on the node's network");
            }
            Some("host") => {
                r.push(name, Severity::Privileged, format!("`{key}: host` shares the node's {key} environment"));
            }
            Some(m) if m.starts_with("container:") || outside(m) => {
                r.push(name, Severity::Privileged, format!("`{key}: {m}` joins a container outside the stack"));
            }
            _ => {}
        }
    }

    for (key, why) in [
        ("cap_add", "adds kernel capabilities"),
        ("devices", "passes host devices into the container"),
        ("device_cgroup_rules", "changes device access rules"),
        ("sysctls", "changes kernel parameters"),
        ("cgroup_parent", "places the container in another cgroup"),
        ("runtime", "uses another container runtime"),
        ("gpus", "passes GPUs into the container"),
    ] {
        let present = match s.get(key) {
            None | Some(Value::Null) => false,
            Some(Value::Array(a)) => !a.is_empty(),
            Some(Value::Object(m)) => !m.is_empty(),
            Some(Value::String(v)) => !v.is_empty(),
            Some(_) => true,
        };

        if present {
            r.push(name, Severity::Privileged, format!("`{key}` {why}"));
        }
    }

    let reservations = svc.pointer("/deploy/resources/reservations/devices");
    if reservations.and_then(Value::as_array).is_some_and(|a| !a.is_empty()) {
        r.push(name, Severity::Privileged, "`deploy.resources.reservations.devices` passes host devices");
    }

    for opt in strings(s.get("security_opt")) {
        let o = opt.replace(':', "=").to_ascii_lowercase();
        if o.contains("unconfined") || o.starts_with("label=disable") || o.contains("no-new-privileges=false") {
            r.push(name, Severity::Privileged, format!("`security_opt: {opt}` turns off a protection"));
        }
    }

    for l in label_names(s.get("labels")).into_iter().filter(|l| FORGE_LABELS.contains(l)) {
        r.push(name, Severity::Blocked, format!("the label `{l}` is reserved: it marks containers Forge deploys"));
    }

    for v in strings(s.get("volumes_from")) {
        if v.starts_with("container:") {
            r.push(name, Severity::Privileged, format!("`volumes_from: {v}` reads a container outside the stack"));
        }
    }

    for key in ["env_file", "label_file"] {
        for f in env_files(s.get(key)) {
            if f.starts_with('/') || f.starts_with('~') || f.split('/').any(|c| c == "..") {
                r.push(name, Severity::Blocked, format!("`{key}: {f}` must be a file inside the stack folder"));
            }
        }
    }

    for v in s.get("volumes").and_then(Value::as_array).into_iter().flatten() {
        check_volume(r, name, v, p);
    }
}

/// The names in a `labels:` mapping or `name=value` list.
fn label_names(v: Option<&Value>) -> Vec<&str> {
    match v {
        Some(Value::Object(m)) => m.keys().map(String::as_str).collect(),
        Some(Value::Array(a)) => a.iter().filter_map(|x| x.as_str()?.split('=').next()).collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn env_files(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::String(s)) => vec![s.clone()],
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_owned).or_else(|| x.get("path")?.as_str().map(str::to_owned)))
            .collect(),
        _ => Vec::new(),
    }
}

pub(crate) fn check_volume(r: &mut Report, svc: &str, v: &Value, p: &Policy) {
    match v {
        Value::String(spec) => {
            let src = spec.split(':').next().unwrap_or_default();

            // A single field is an anonymous volume (container path only).
            if spec.contains(':') && is_path_source(src) {
                check_host_path(r, svc, "bind mount", src, p);
            }
        }
        Value::Object(m) => {
            let kind = m.get("type").and_then(Value::as_str).unwrap_or("volume");
            let src = m.get("source").and_then(Value::as_str).unwrap_or_default();

            match kind {
                "bind" => check_host_path(r, svc, "bind mount", src, p),
                "volume" | "tmpfs" | "image" => {}
                "npipe" | "cluster" => r.push(svc, Severity::Blocked, format!("volume type `{kind}` is not supported")),
                k => r.push(svc, Severity::Blocked, format!("unknown volume type `{k}`")),
            }
        }
        _ => r.push(svc, Severity::Blocked, "a volume must be a string or a mapping"),
    }
}
