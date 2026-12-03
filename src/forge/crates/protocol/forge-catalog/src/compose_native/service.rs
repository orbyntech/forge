//! Parsing one service and its `x-forge` extensions.

use std::net::IpAddr;

use forge_core::model::NodeFailurePolicy;
use serde_json::Value;

use crate::apps::Runtime;
use crate::console_link::ConsoleLink;
use crate::secret_files::FileKind;

use super::*;

pub(crate) fn service(name: &str, v: &Value, declared: &Declared) -> Res<FileService> {
    let base = format!("services.{name}");

    if !crate::apps::valid_slug(name, 40) {
        return Err(err(&base, "service names are lowercase letters, digits and dashes (max 40)"));
    }

    let m = v.as_object().ok_or_else(|| err(&base, "a mapping"))?;

    for (k, x) in m {
        if let Some(why) = refused_service_key(k, x) {
            return Err(err(&format!("{base}.{k}"), why));
        }

        if !SERVICE_KEYS.contains(&k.as_str()) && !k.starts_with("x-") {
            return Err(err(&format!("{base}.{k}"), "unknown key; see the services file reference"));
        }
    }

    let p = |k: &str| format!("{base}.{k}");
    let mut spec = NativeSpec::default();
    let mut orch = Orchestration::default();
    let mut runtime = Runtime::Container;
    let mut on_node_failure = None;
    let mut mesh = None;
    let mut console = None;

    if let Some(x) = m.get("x-forge") {
        let ext = x_forge(x, &p("x-forge"))?;
        runtime = ext.runtime;
        spec.listen_port = ext.listen_port;
        on_node_failure = ext.on_node_failure;
        mesh = ext.mesh;
        console = ext.console;
    }

    for (k, x) in m {
        let path = p(k);

        match k.as_str() {
            "image" => spec.image = string(x, &path)?,
            "command" => spec.command = command(x, &path)?,
            "entrypoint" => spec.entrypoint = entrypoint(x, &path)?,
            "working_dir" => spec.working_dir = string(x, &path)?,
            "ports" => {
                spec.ports = list(x, &path)?
                    .iter()
                    .enumerate()
                    .map(|(i, e)| port(e, &format!("{path}[{i}]")))
                    .collect::<Res<_>>()?
            }
            "volumes" => {
                for (i, e) in list(x, &path)?.iter().enumerate() {
                    match volume(e, &format!("{path}[{i}]"))? {
                        Mount::Volume(s) => spec.volumes.push(s),
                        Mount::Tmpfs(t) => spec.options.tmpfs.push(t),
                    }
                }
            }
            "healthcheck" => spec.healthcheck = healthcheck(x, &path)?,
            "user" => spec.user = string(x, &path)?,
            "hostname" => spec.hostname = string(x, &path)?,
            "labels" => spec.labels = pairs(x, &path, '=')?,
            "extra_hosts" => spec.extra_hosts = extra_hosts(x, &path)?,
            "cap_add" => spec.options.cap_add = strings(x, &path)?,
            "cap_drop" => spec.options.cap_drop = strings(x, &path)?,
            "ulimits" => spec.options.ulimits = ulimits(x, &path)?,
            "tmpfs" => {
                for (i, s) in strings(x, &path)?.iter().enumerate() {
                    spec.options.tmpfs.push(tmpfs(s, &format!("{path}[{i}]"))?);
                }
            }
            "dns" => {
                spec.options.dns = strings(x, &path)?
                    .iter()
                    .map(|s| s.parse::<IpAddr>().map_err(|_| err(&path, format!("`{s}` is not an IP address"))))
                    .collect::<Res<_>>()?;
            }
            "sysctls" => spec.options.sysctls = pairs(x, &path, '=')?,
            "devices" => spec.options.devices = devices(x, &path)?,
            "init" => spec.options.init = boolean(x, &path)?,
            "read_only" => spec.read_only = boolean(x, &path)?,
            "stop_grace_period" => spec.stop_timeout_secs = duration_secs(x, &path)?,
            "networks" => spec.options.networks = service_networks(x, &path, &declared.networks)?,
            "secrets" => spec.secret_files.extend(service_objects(x, &path, FileKind::Secret, declared)?),
            "configs" => spec.secret_files.extend(service_objects(x, &path, FileKind::Config, declared)?),
            "restart" => (spec.options.restart_policy, spec.options.restart_max_attempts) = restart(x, &path)?,
            "depends_on" => orch.depends_on = depends_on(x, &path)?,
            // environment, deploy and x-forge are read below; other `x-`
            // keys are Compose extension fields, ignored by design.
            _ => {}
        }
    }

    let env = match m.get("environment") {
        Some(x) => environment(x, &p("environment"))?,
        None => Vec::new(),
    };

    if let Some(d) = m.get("deploy") {
        deploy(d, &p("deploy"), &mut spec, &mut orch, m.contains_key("restart"))?;
    }

    crate::secret_files::validate_refs(&spec.secret_files).map_err(|m| err(&base, m))?;

    match runtime {
        Runtime::Container if spec.image.trim().is_empty() => return Err(err(&p("image"), "required")),
        Runtime::Systemd if !spec.image.is_empty() => {
            return Err(err(&p("image"), "a native (x-forge.runtime: systemd) service runs a command, not an image"));
        }
        Runtime::Systemd if spec.command.trim().is_empty() => {
            return Err(err(&p("command"), "required for a native service"));
        }
        _ => {}
    }

    Ok(FileService { name: name.to_owned(), runtime, spec, env, orchestration: orch, on_node_failure, mesh, console })
}

/// `x-forge` on a service.
pub(crate) struct Extensions {
    pub(crate) runtime: Runtime,
    pub(crate) listen_port: Option<u16>,
    pub(crate) on_node_failure: Option<NodeFailurePolicy>,
    pub(crate) mesh: Option<bool>,
    pub(crate) console: Option<ConsoleLink>,
}

pub(crate) fn x_forge(v: &Value, path: &str) -> Res<Extensions> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping"))?;
    let mut out =
        Extensions { runtime: Runtime::Container, listen_port: None, on_node_failure: None, mesh: None, console: None };

    for (k, x) in m {
        let p = format!("{path}.{k}");

        match k.as_str() {
            "runtime" => {
                out.runtime = match string(x, &p)?.as_str() {
                    "container" => Runtime::Container,
                    "systemd" => Runtime::Systemd,
                    _ => return Err(err(&p, "container or systemd")),
                };
            }
            "listen_port" => {
                let n = uint(x, &p)?;
                out.listen_port =
                    Some(u16::try_from(n).ok().filter(|n| *n > 0).ok_or_else(|| err(&p, "a port (1-65535)"))?);
            }
            "on_node_failure" => {
                out.on_node_failure = Some(match string(x, &p)?.as_str() {
                    "move" => NodeFailurePolicy::Move,
                    "alert" => NodeFailurePolicy::Alert,
                    _ => return Err(err(&p, "move or alert")),
                });
            }
            "mesh" => out.mesh = Some(boolean(x, &p)?),
            "console" => out.console = Some(console_link(x, &p)?),
            "strategy" | "health" | "ingress" | "nodes" | "artifact" => {
                return Err(err(
                    &p,
                    "not supported in a services file yet: use forge.deploy.yaml (strategy, health, artifact) or the console",
                ));
            }
            _ => return Err(err(&p, "unknown key; see the services file reference")),
        }
    }

    Ok(out)
}

/// `x-forge.console`: `{port, path, scheme}`.
pub(crate) fn console_link(v: &Value, path: &str) -> Res<ConsoleLink> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping with port, path and scheme"))?;

    for k in m.keys() {
        if !matches!(k.as_str(), "port" | "path" | "scheme") {
            return Err(err(&format!("{path}.{k}"), "unknown key; port, path or scheme"));
        }
    }

    let c: ConsoleLink = serde_json::from_value(v.clone()).map_err(|e| err(path, e.to_string()))?;
    c.validate().map_err(|e| err(path, e))?;

    Ok(c)
}
