//! Writing a stored service back as compose.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Map, Value, json};

use crate::apps::Runtime;
use crate::container_opts::RestartPolicy;
use crate::secret_files::{FileKind, FileRef};
use crate::swarm_service::ServiceMode;

use super::*;

/// A stored service as a file entry: its spec (with the orchestration
/// under [`SPEC_KEY`]) and its plain variables. Secret variables are never
/// written.
pub fn from_stored(name: &str, runtime: &str, spec: &Value, env: Vec<(String, String)>) -> Result<FileService, String> {
    let runtime = match runtime {
        "container" => Runtime::Container,
        "systemd" => Runtime::Systemd,
        other => return Err(format!("a {other} service cannot be written as a services file")),
    };

    let native: NativeSpec = serde_json::from_value(spec.clone()).map_err(|e| format!("stored spec: {e}"))?;

    let orchestration = match spec.get(SPEC_KEY).filter(|v| !v.is_null()) {
        Some(v) => serde_json::from_value(v.clone()).map_err(|e| format!("stored orchestration: {e}"))?,
        None => Orchestration::default(),
    };

    let on_node_failure = spec.get("on_node_failure").and_then(|v| serde_json::from_value(v.clone()).ok());
    let mesh = spec.get("mesh").and_then(Value::as_bool);

    let console = match spec.get(crate::console_link::SPEC_KEY).filter(|v| !v.is_null()) {
        Some(v) => Some(serde_json::from_value(v.clone()).map_err(|e| format!("stored console link: {e}"))?),
        None => None,
    };

    Ok(FileService { name: name.to_owned(), runtime, spec: native, env, orchestration, on_node_failure, mesh, console })
}

/// Writes services as a services file that [`parse`] reads back.
#[must_use]
pub fn export(name: Option<&str>, services: &[FileService]) -> String {
    let mut top = Map::new();

    if let Some(n) = name {
        top.insert("name".into(), json!(n));
    }

    let keys = object_keys(services);
    let mut list = Map::new();

    for s in services {
        list.insert(s.name.clone(), service_value(s, &keys));
    }

    top.insert("services".into(), Value::Object(list));

    // Secrets and configs name their vault items.
    for kind in [FileKind::Secret, FileKind::Config] {
        let m: Map<String, Value> = keys
            .iter()
            .filter(|((k, _), _)| *k == kind)
            .map(|((_, item), key)| {
                let def =
                    if key == item { json!({ "external": true }) } else { json!({ "external": true, "name": item }) };

                (key.clone(), def)
            })
            .collect();

        if !m.is_empty() {
            top.insert(kind.section().into(), Value::Object(m));
        }
    }

    // Networks the services connect to are declared as external.
    let networks: BTreeSet<&String> = services.iter().flat_map(|s| &s.spec.options.networks).collect();

    if !networks.is_empty() {
        let m: Map<String, Value> = networks.into_iter().map(|n| (n.clone(), json!({ "external": true }))).collect();
        top.insert("networks".into(), Value::Object(m));
    }

    crate::stacks::to_yaml(&Value::Object(top))
}

/// One container service as a plain Compose service for a compose stack
/// (issue #88): no Forge extension (`x-forge`) and, of `deploy`, only the
/// resource limits. Refused for a native service and for vault-mounted
/// secret or config files, which compose stacks do not take.
pub fn compose_service(s: &FileService) -> Result<Value, String> {
    if s.runtime != Runtime::Container {
        return Err("only a container service can become a compose stack".into());
    }

    if !s.spec.secret_files.is_empty() {
        return Err("the service mounts credential vault files, which a compose stack cannot; remove them first".into());
    }

    let mut v = service_value(s, &BTreeMap::new());

    if let Some(m) = v.as_object_mut() {
        m.remove("x-forge");
        let resources = m.get("deploy").and_then(|d| d.get("resources")).cloned();
        m.remove("deploy");

        if let Some(r) = resources {
            m.insert("deploy".into(), json!({ "resources": r }));
        }
    }

    Ok(v)
}

/// The compose key of every referenced vault item: the item name when it
/// is a valid key, otherwise a cleaned form made unique.
pub(crate) fn object_keys(services: &[FileService]) -> BTreeMap<(FileKind, String), String> {
    let mut out: BTreeMap<(FileKind, String), String> = BTreeMap::new();

    for r in services.iter().flat_map(|s| &s.spec.secret_files) {
        if out.contains_key(&(r.kind, r.item.clone())) {
            continue;
        }

        let base = if object_key_ok(&r.item) {
            r.item.clone()
        } else {
            let cleaned: String =
                r.item.chars().map(|c| if c.is_ascii_alphanumeric() || "._-".contains(c) { c } else { '_' }).collect();
            cleaned.chars().take(56).collect()
        };

        let taken = |k: &str| out.iter().any(|((kind, _), v)| *kind == r.kind && v == k);
        let mut key = base.clone();
        let mut n = 2;

        while taken(&key) {
            key = format!("{base}-{n}");
            n += 1;
        }

        out.insert((r.kind, r.item.clone()), key);
    }

    out
}

/// A service's `secrets:` or `configs:` entries in long syntax, leaving
/// out what equals the default.
pub(crate) fn objects_value(s: &FileService, kind: FileKind, keys: &BTreeMap<(FileKind, String), String>) -> Value {
    let list: Vec<Value> = s
        .spec
        .secret_files
        .iter()
        .filter(|r| r.kind == kind)
        .map(|r| {
            let key = keys.get(&(kind, r.item.clone())).cloned().unwrap_or_else(|| r.item.clone());
            let mut m = Map::new();
            m.insert("source".into(), json!(key));

            if r.target != FileRef::target_for(kind, &key, None) {
                m.insert("target".into(), json!(r.target));
            }

            if let Some(mode) = r.mode {
                m.insert("mode".into(), json!(format!("0{mode:o}")));
            }

            if let Some(uid) = r.uid {
                m.insert("uid".into(), json!(uid.to_string()));
            }

            if let Some(gid) = r.gid {
                m.insert("gid".into(), json!(gid.to_string()));
            }

            Value::Object(m)
        })
        .collect();

    Value::Array(list)
}

pub(crate) fn put(m: &mut Map<String, Value>, k: &str, v: Value) {
    let empty = match &v {
        Value::Null => true,
        Value::String(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::Bool(b) => !b,
        Value::Number(_) => false,
    };

    if !empty {
        m.insert(k.to_owned(), v);
    }
}

pub(crate) fn secs(n: u32) -> String {
    format!("{n}s")
}

pub(crate) fn millis_cpus(n: u32) -> String {
    let whole = n / 1000;
    let frac = n % 1000;

    if frac == 0 { whole.to_string() } else { format!("{whole}.{}", format!("{frac:03}").trim_end_matches('0')) }
}

pub(crate) fn service_value(s: &FileService, keys: &BTreeMap<(FileKind, String), String>) -> Value {
    let spec = &s.spec;
    let o = &spec.options;
    let mut m = Map::new();
    put(&mut m, "image", json!(spec.image));
    put(&mut m, "command", json!(spec.command));
    put(&mut m, "entrypoint", json!(spec.entrypoint));
    put(&mut m, "working_dir", json!(spec.working_dir));

    let env: Map<String, Value> = s.env.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    put(&mut m, "environment", Value::Object(env));
    put(&mut m, "ports", json!(spec.ports));

    let mut volumes: Vec<Value> = spec.volumes.iter().map(|v| json!(v)).collect();
    volumes.extend(
        o.tmpfs
            .iter()
            .filter(|t| t.size_mb > 0)
            .map(|t| json!({ "type": "tmpfs", "target": t.target, "tmpfs": { "size": format!("{}M", t.size_mb) } })),
    );
    put(&mut m, "volumes", Value::Array(volumes));
    put(
        &mut m,
        "tmpfs",
        json!(o.tmpfs.iter().filter(|t| t.size_mb == 0).map(|t| t.target.clone()).collect::<Vec<_>>()),
    );

    if let Some(hc) = &spec.healthcheck {
        m.insert(
            "healthcheck".into(),
            json!({
                "test": ["CMD-SHELL", hc.command],
                "interval": secs(hc.interval_secs),
                "timeout": secs(hc.timeout_secs),
                "retries": hc.retries,
                "start_period": secs(hc.start_period_secs),
            }),
        );

        if hc.start_interval_secs > 0 {
            m["healthcheck"]["start_interval"] = secs(hc.start_interval_secs).into();
        }
    }

    put(&mut m, "user", json!(spec.user));
    put(&mut m, "hostname", json!(spec.hostname));
    let labels: Map<String, Value> = spec.labels.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    put(&mut m, "labels", Value::Object(labels));
    put(&mut m, "extra_hosts", json!(spec.extra_hosts));
    put(&mut m, "cap_add", json!(o.cap_add));
    put(&mut m, "cap_drop", json!(o.cap_drop));

    let ulimits: Map<String, Value> =
        o.ulimits.iter().map(|u| (u.name.clone(), json!({ "soft": u.soft, "hard": u.hard }))).collect();
    put(&mut m, "ulimits", Value::Object(ulimits));
    put(&mut m, "dns", json!(o.dns.iter().map(ToString::to_string).collect::<Vec<_>>()));

    let sysctls: Map<String, Value> = o.sysctls.iter().map(|(k, v)| (k.clone(), json!(v))).collect();
    put(&mut m, "sysctls", Value::Object(sysctls));

    let devices: Vec<Value> = o
        .devices
        .iter()
        .map(|d| json!({ "source": d.host, "target": d.container, "permissions": d.permissions }))
        .map(|mut v| {
            if let Some(obj) = v.as_object_mut() {
                obj.retain(|_, x| x.as_str().is_some_and(|s| !s.is_empty()));
            }

            v
        })
        .collect();
    put(&mut m, "devices", Value::Array(devices));
    put(&mut m, "init", json!(o.init));
    put(&mut m, "read_only", json!(spec.read_only));

    if spec.stop_timeout_secs > 0 {
        m.insert("stop_grace_period".into(), json!(secs(spec.stop_timeout_secs)));
    }

    put(&mut m, "networks", json!(o.networks));

    let restart = match (o.restart_policy, o.restart_max_attempts) {
        (Some(RestartPolicy::OnFailure), n) if n > 0 => Some(format!("on-failure:{n}")),
        (Some(p), _) => Some(p.docker_name().to_owned()),
        (None, _) if !spec.restart => Some("no".to_owned()),
        (None, _) => None,
    };

    if let Some(r) = restart {
        m.insert("restart".into(), json!(r));
    }

    put(&mut m, "secrets", objects_value(s, FileKind::Secret, keys));
    put(&mut m, "configs", objects_value(s, FileKind::Config, keys));
    put(&mut m, "deploy", deploy_value(s));
    put(&mut m, "depends_on", json!(s.orchestration.depends_on));

    let mut ext = Map::new();

    if s.runtime == Runtime::Systemd {
        ext.insert("runtime".into(), json!("systemd"));
    }

    if let Some(p) = spec.listen_port {
        ext.insert("listen_port".into(), json!(p));
    }

    if let Some(p) = s.on_node_failure {
        ext.insert("on_node_failure".into(), json!(p));
    }

    if let Some(mesh) = s.mesh {
        ext.insert("mesh".into(), json!(mesh));
    }

    if let Some(c) = &s.console {
        ext.insert("console".into(), json!(c));
    }

    put(&mut m, "x-forge", Value::Object(ext));

    Value::Object(m)
}

pub(crate) fn deploy_value(s: &FileService) -> Value {
    let o = &s.orchestration;
    let mut d = Map::new();

    match o.mode {
        ServiceMode::Global => {
            d.insert("mode".into(), json!("global"));
        }
        ServiceMode::Replicated => {
            d.insert("replicas".into(), json!(o.replicas));
        }
    }

    let mut constraints: Vec<String> = o.nodes.iter().map(|n| format!("node.hostname == {n}")).collect();
    constraints.extend(o.node_tags.iter().map(|(k, v)| format!("node.labels.{k} == {v}")));
    let mut placement = Map::new();
    put(&mut placement, "constraints", json!(constraints));

    if let Some(k) = &o.spread {
        placement.insert("preferences".into(), json!([{ "spread": format!("node.labels.{k}") }]));
    }

    put(&mut d, "placement", Value::Object(placement));

    let mut resources = Map::new();
    let mut limits = Map::new();

    if s.spec.cpu_millis > 0 {
        limits.insert("cpus".into(), json!(millis_cpus(s.spec.cpu_millis)));
    }

    if s.spec.memory_mb > 0 {
        limits.insert("memory".into(), json!(format!("{}M", s.spec.memory_mb)));
    }

    let mut reservations = Map::new();

    if o.reserve_cpu_millis > 0 {
        reservations.insert("cpus".into(), json!(millis_cpus(o.reserve_cpu_millis)));
    }

    if o.reserve_memory_mb > 0 {
        reservations.insert("memory".into(), json!(format!("{}M", o.reserve_memory_mb)));
    }

    put(&mut resources, "limits", Value::Object(limits));
    put(&mut resources, "reservations", Value::Object(reservations));
    put(&mut d, "resources", Value::Object(resources));

    for (key, policy) in [("update_config", &o.update), ("rollback_config", &o.rollback)] {
        if let Some(u) = policy {
            d.insert(
                key.into(),
                json!({
                    "parallelism": u.parallelism,
                    "delay": secs(u.delay_secs),
                    "order": u.order,
                    "failure_action": u.failure_action,
                    "monitor": secs(u.monitor_secs),
                    "max_failure_ratio": u.max_failure_ratio,
                }),
            );
        }
    }

    Value::Object(d)
}
