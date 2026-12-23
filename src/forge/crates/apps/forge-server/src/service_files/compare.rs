//! How a service file entry maps onto a stored service, and which fields
//! differ between the stored service and the one a file asks for.

use forge_catalog::compose_native::{self, FileService};
use forge_core::model::Service;
use forge_secrets::Envelope;
use serde_json::Value;

use super::{DEFAULT_SOURCE, Scene, file_entry};
use crate::service_spec::{AppInput, EnvInput, apply_input};

/// The service's editable fields from a file entry. Secret variables the
/// service already has stay (a file never carries secret values, only
/// vault item names for secret files); everything
/// a file does not set (runtimes, package env files, log size) keeps the
/// stored value.
pub(super) fn input_from(fs: &FileService, existing: Option<&Service>) -> AppInput {
    let s = &fs.spec;
    let mut env: Vec<EnvInput> =
        fs.env.iter().map(|(k, v)| EnvInput { key: k.clone(), value: Some(v.clone()), secret: false }).collect();

    for e in existing.map(|a| a.env.as_slice()).unwrap_or_default() {
        if e.secret && !fs.env.iter().any(|(k, _)| *k == e.key) {
            env.push(EnvInput { key: e.key.clone(), value: None, secret: true });
        }
    }

    let stored = |k: &str| existing.and_then(|a| a.spec.get(k)).cloned().unwrap_or(Value::Null);

    AppInput {
        environment_id: None,
        name: Some(fs.name.clone()),
        runtime: match fs.runtime {
            forge_catalog::Runtime::Container => "container".into(),
            forge_catalog::Runtime::Systemd => "systemd".into(),
        },
        command: s.command.clone(),
        working_dir: s.working_dir.clone(),
        listen_port: s.listen_port,
        image: s.image.clone(),
        ports: s.ports.clone(),
        volumes: s.volumes.clone(),
        // A stored value that does not read back is dropped: the file is
        // the source of truth for everything else.
        env_files: serde_json::from_value(stored("env_files")).unwrap_or_default(),
        restart: s.restart,
        env,
        dependencies: serde_json::from_value(stored("dependencies")).unwrap_or_default(),
        cpu_millis: s.cpu_millis,
        memory_mb: s.memory_mb,
        entrypoint: s.entrypoint.clone(),
        user: s.user.clone(),
        hostname: s.hostname.clone(),
        labels: s.labels.clone(),
        extra_hosts: s.extra_hosts.clone(),
        healthcheck: s.healthcheck.clone(),
        stop_timeout_secs: s.stop_timeout_secs,
        read_only: s.read_only,
        log_max_mb: stored("log_max_mb").as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0),
        swarm: None,
        mesh: fs.mesh,
        on_node_failure: fs.on_node_failure,
        options: s.options.clone(),
        orchestration: Some(fs.orchestration.clone()),
        secret_files: s.secret_files.clone(),
        console: fs.console.clone(),
        // A services file has no field for it: keep the service's choice.
        inject_log_key: existing.is_some_and(crate::service_spec::injects_log_key),
        collect_logs: existing.is_some_and(crate::service_spec::collects_logs),
        // Nor for log files: keep the stored list.
        log_files: existing
            .and_then(|e| e.spec.get("log_files"))
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default(),
        version: None,
    }
}

/// The spec keys (and `environment variables`, `runtime`, `source`) that
/// differ between the stored service and its desired state.
pub(super) fn changed_fields(old: &Service, new: &Service) -> Vec<String> {
    let mut out = Vec::new();

    if old.runtime != new.runtime {
        out.push("runtime".to_owned());
    }

    let empty = serde_json::Map::new();
    let a = old.spec.as_object().unwrap_or(&empty);
    let b = new.spec.as_object().unwrap_or(&empty);
    let keys: std::collections::BTreeSet<&String> = a.keys().chain(b.keys()).collect();

    for k in keys {
        let x = a.get(k).filter(|v| !is_blank(v));
        let y = b.get(k).filter(|v| !is_blank(v));

        if x != y {
            out.push(k.clone());
        }
    }

    let vars = |s: &Service| {
        s.env.iter().map(|e| (e.key.clone(), e.value.clone(), e.secret, e.sealed.clone())).collect::<Vec<_>>()
    };

    if vars(old) != vars(new) {
        out.push("environment variables".to_owned());
    }

    // A console-made service (no source) taken up by an unnamed file is not
    // a change people act on; moving between named files is.
    if old.source != new.source && !(old.source.is_empty() && new.source == DEFAULT_SOURCE) {
        out.push("source".to_owned());
    }

    out
}

/// Absent and empty compare equal (an older stored spec may lack a key).
fn is_blank(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Array(a) => a.is_empty(),
        Value::Object(o) => o.is_empty(),
        Value::String(s) => s.is_empty(),
        Value::Bool(b) => !b,
        Value::Number(n) => n.as_u64() == Some(0),
    }
}

/// `existing` as applying its own exported file would store it: the
/// service is written as a file, read back and applied, the same path
/// the edited file takes. A console-made spec leaves defaults out or
/// spells them differently (no orchestration, `restart: false` where a
/// file reads `restart: no` as a policy), so the plan compares like with
/// like and lists only real changes. When the service does not read back
/// as a file, the stored one is compared as before: the plan then
/// over-reports, it never hides a change.
pub(super) fn as_a_file_stores(envelope: &Envelope, scene: &Scene, existing: &Service) -> Service {
    let read_back = file_entry(existing).ok().and_then(|fs| {
        let text = compose_native::export(None, &[fs]);
        let tree = forge_catalog::yaml::parse_document(&text).ok()?;

        compose_native::parse(&tree).ok()?.services.into_iter().next()
    });
    let Some(fs) = read_back else { return existing.clone() };
    let mut base = existing.clone();

    match apply_input(envelope, existing.updated_at, &mut base, &scene.slug, input_from(&fs, Some(existing))) {
        Ok(()) => base,
        Err(_) => existing.clone(),
    }
}
