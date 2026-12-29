//! Container apps through the Docker Engine API.

use std::path::Path;
use std::time::Duration;

use forge_catalog::AppSpec;
use forge_catalog::swarm::RegistryAuth;
use serde_json::{Value, json};

use crate::docker;

use super::error::{AppsError, AppsResult};
use super::*;
use crate::error::AgentError;

/// Resource limits, identity, health check and logging from the spec.
pub(crate) fn apply_container_options(body: &mut Value, spec: &AppSpec) {
    let host = &mut body["HostConfig"];

    if spec.cpu_millis > 0 {
        host["NanoCpus"] = json!(u64::from(spec.cpu_millis) * 1_000_000);
    }

    if spec.memory_mb > 0 {
        host["Memory"] = json!(u64::from(spec.memory_mb) * 1024 * 1024);
    }

    if spec.read_only {
        host["ReadonlyRootfs"] = json!(true);
    }

    // `forge-node` reaches the node's log listener (D-142), unless the app
    // names that host itself.
    let mut hosts = spec.extra_hosts.clone();
    if !hosts.iter().any(|h| h.split(':').next() == Some("forge-node")) {
        hosts.push(forge_catalog::apps::LOG_HOST_ENTRY.to_owned());
    }

    host["ExtraHosts"] = json!(hosts);

    if spec.log_max_mb > 0 {
        host["LogConfig"] =
            json!({ "Type": "json-file", "Config": { "max-size": format!("{}m", spec.log_max_mb), "max-file": "3" } });
    }

    if !spec.entrypoint.trim().is_empty() {
        body["Entrypoint"] = json!(spec.entrypoint.split_whitespace().collect::<Vec<_>>());
    }

    if !spec.user.is_empty() {
        body["User"] = json!(spec.user);
    }

    if !spec.hostname.is_empty() {
        body["Hostname"] = json!(spec.hostname);
    }

    if spec.stop_timeout_secs > 0 {
        body["StopTimeout"] = json!(spec.stop_timeout_secs);
    }

    for (k, v) in &spec.labels {
        body["Labels"][k] = json!(v);
    }

    apply_runtime_options(body, spec);

    if let Some(hc) = &spec.healthcheck {
        let ns = |s: u32| u64::from(s) * 1_000_000_000;
        body["Healthcheck"] = json!({
            "Test": ["CMD-SHELL", hc.command],
            "Interval": ns(hc.interval_secs),
            "Timeout": ns(hc.timeout_secs),
            "Retries": hc.retries,
            "StartPeriod": ns(hc.start_period_secs),
            "StartInterval": ns(hc.start_interval_secs),
        });
    }
}

/// Capabilities, ulimits, tmpfs, DNS, sysctls, devices and init
/// (`design/plans/service-orchestration.md` step 1). The server approved the
/// privileged ones; the spec was validated on both sides.
pub(crate) fn apply_runtime_options(body: &mut Value, spec: &AppSpec) {
    let host = &mut body["HostConfig"];
    let cap = |c: &String| c.strip_prefix("CAP_").unwrap_or(c).to_owned();

    if !spec.cap_add.is_empty() {
        host["CapAdd"] = json!(spec.cap_add.iter().map(cap).collect::<Vec<_>>());
    }

    if !spec.cap_drop.is_empty() {
        host["CapDrop"] = json!(spec.cap_drop.iter().map(cap).collect::<Vec<_>>());
    }

    if !spec.ulimits.is_empty() {
        let u: Vec<Value> =
            spec.ulimits.iter().map(|u| json!({ "Name": u.name, "Soft": u.soft, "Hard": u.hard })).collect();
        host["Ulimits"] = json!(u);
    }

    for t in &spec.tmpfs {
        let opts = if t.size_mb > 0 { format!("size={}m", t.size_mb) } else { String::new() };
        host["Tmpfs"][&t.target] = json!(opts);
    }

    if !spec.dns.is_empty() {
        host["Dns"] = json!(spec.dns.iter().map(ToString::to_string).collect::<Vec<_>>());
    }

    for (k, v) in &spec.sysctls {
        host["Sysctls"][k] = json!(v);
    }

    if !spec.devices.is_empty() {
        let d: Vec<Value> = spec
            .devices
            .iter()
            .map(|d| {
                let inside = if d.container.is_empty() { &d.host } else { &d.container };
                let perms = if d.permissions.is_empty() { "rwm" } else { &d.permissions };

                json!({ "PathOnHost": d.host, "PathInContainer": inside, "CgroupPermissions": perms })
            })
            .collect();
        host["Devices"] = json!(d);
    }

    if spec.init {
        host["Init"] = json!(true);
    }
}

/// Writes a container's secret and config files (D-179), or removes its
/// folder when it has none, and returns its binds: the volumes plus each
/// file read-only at its target.
pub(crate) async fn container_files(spec: &AppSpec) -> AppsResult<Vec<String>> {
    let dir = crate::apps::secret_files::dir_of(spec);
    let mut binds = spec.volumes.clone();
    let files = spec.files.clone();
    let target = dir.clone();

    tokio::task::spawn_blocking(move || {
        if files.is_empty() {
            crate::apps::secret_files::remove(&target)
        } else {
            crate::apps::secret_files::sync(&target, &files, crate::apps::secret_files::Reader::Container)
        }
    })
    .await
    .map_err(AppsError::from)??;

    binds.extend(file_binds(&dir.to_string_lossy(), &spec.files));

    Ok(binds)
}

/// `host:container:ro` binds for `files` kept in `dir`.
pub(crate) fn file_binds(dir: &str, files: &[forge_catalog::secret_files::MountedFile]) -> Vec<String> {
    files.iter().map(|f| format!("{dir}/{}:{}:ro", f.name, f.target)).collect()
}

/// Replaces the service's container `name` with a new one built from `spec`
/// and starts it. Someone else's container of that name is never touched.
pub(crate) async fn create_and_start(spec: &AppSpec, name: &str, t: Duration) -> AppsResult<()> {
    let (_, _, image_ref) = pull_ref(&spec.image);
    make_way(Path::new(docker::SOCKET), spec, t).await?;
    let (exposed, bindings) = super::ports::port_bindings(&spec.ports);
    let mut owner: Option<Option<(u32, Option<u32>)>> = None;

    // Host folders: the policy again (Docker socket, system and
    // Forge paths), made without following links, then the
    // resolved path checked too (see `stacks::walk_host_path`).
    for v in &spec.volumes {
        // Named volumes live in Docker's own storage: no host path.
        let Some(host) = forge_catalog::apps::volume_host_path(v) else { continue };
        if let Some(why) = forge_catalog::stacks::protected_host_path(host) {
            return Err(AppsError::VolumeRefused { volume: v.clone(), why: why.to_owned() });
        }

        let fresh = std::fs::symlink_metadata(host).is_err();
        crate::stacks::compose::walk_host_path(host, true).map_err(AgentError::from)?;
        let real =
            std::fs::canonicalize(host).map_err(|source| AppsError::HostPath { path: host.to_owned(), source })?;

        if let Some(why) = forge_catalog::stacks::protected_host_path(&real.to_string_lossy()) {
            return Err(AppsError::VolumeResolves {
                volume: v.clone(),
                real: real.display().to_string(),
                why: why.to_owned(),
            });
        }

        // A folder Forge just made belongs to the container's user, so
        // images that run as a non-root id can write to it. Existing
        // folders keep their owner.
        if fresh {
            if owner.is_none() {
                owner = Some(container_ids(spec, &image_ref).await);
            }

            if let Some(Some((uid, gid))) = owner {
                std::os::unix::fs::lchown(&real, Some(uid), gid)
                    .map_err(|source| AppsError::HostPath { path: host.to_owned(), source })?;
            }
        }
    }

    let env: Vec<String> = load_env(spec).into_iter().map(|(k, v)| format!("{k}={v}")).collect();
    let binds = container_files(spec).await?;
    let mut body = json!({
        "Image": image_ref,
        "Env": env,
        "Labels": {
            "forge.app": format!("{}/{}", spec.environment, spec.name),
            "forge.slot": spec.slot,
            "forge.release": spec.release,
        },
        "ExposedPorts": exposed,
        "HostConfig": {
            "PortBindings": bindings,
            "Binds": binds,
            "RestartPolicy": {
                "Name": spec.effective_restart().docker_name(),
                "MaximumRetryCount": spec.restart_max_attempts,
            },
        },
    });

    if !spec.command.trim().is_empty() {
        body["Cmd"] = json!(["/bin/sh", "-c", spec.command.trim()]);
    }

    apply_container_options(&mut body, spec);

    // Without an answer the image's own timings apply: slower, not wrong.
    let image = docker::api("GET", &format!("/images/{image_ref}/json"), None, Duration::from_secs(15)).await;
    super::first_check::check_early(&mut body, image.ok().flatten().as_ref());

    docker::api("POST", &format!("/containers/create?name={name}"), Some(&body), t).await?;

    // From here the container exists: a failure removes it again, so a
    // failed deploy leaves no `Created` container behind. It is the one
    // this deploy made (the old one of the same name went above); another
    // slot's container from the running release is never touched.
    discard_on_failure(Path::new(docker::SOCKET), name, t, connect_and_start(spec, name, t)).await
}

/// Runs `steps` on the just-created container `name`; when they fail,
/// removes it through the Docker socket at `socket` and returns their error.
pub(crate) async fn discard_on_failure(
    socket: &Path,
    name: &str,
    t: Duration,
    steps: impl std::future::Future<Output = AppsResult<()>>,
) -> AppsResult<()> {
    if let Err(e) = steps.await {
        discard_created(socket, name, t).await;

        return Err(e);
    }

    Ok(())
}

/// Connects the just-created container `name` to its networks and starts it.
async fn connect_and_start(spec: &AppSpec, name: &str, t: Duration) -> AppsResult<()> {
    // The cluster container network as a second network, so the
    // default bridge (and its published ports) stays as it was.
    if let Some(net) = &spec.mesh_network {
        let connect = json!({ "Container": name });
        docker::api("POST", &format!("/networks/{net}/connect"), Some(&connect), t).await?;
    }

    // Extra networks the operator named; they must already exist.
    for net in &spec.networks {
        let connect = json!({ "Container": name });
        docker::api("POST", &format!("/networks/{net}/connect"), Some(&connect), t)
            .await
            .map_err(|source| AppsError::NetworkConnect { net: net.clone(), source })?;
    }

    docker::api("POST", &format!("/containers/{name}/start"), None, t).await.map_err(|e| start_error(spec, e))?;

    Ok(())
}

/// A start that failed because a published host port is taken names the
/// ports; any other failure stays as Docker reported it.
pub(crate) fn start_error(spec: &AppSpec, e: AgentError) -> AppsError {
    let text = e.to_string();
    let taken = text.contains("address already in use") || text.contains("port is already allocated");

    if taken && !spec.ports.is_empty() {
        return AppsError::HostPortInUse { ports: spec.ports.join(", "), source: e };
    }

    AppsError::Agent(e)
}

/// Removes container `name`, which a failed deploy just created, through
/// the Docker socket at `socket`. Gone already is fine. A failure is only
/// logged: the deploy's own error is the one to report, and the next deploy
/// removes the leftover before it creates its container.
pub(crate) async fn discard_created(socket: &Path, name: &str, t: Duration) {
    let path = format!("/containers/{name}?force=1");

    match docker::call_at(socket, "DELETE", &path, None, t).await {
        Ok((status, _)) if (200..300).contains(&status) || status == 404 => {
            tracing::info!(container = name, "removed the container of the failed deploy");
        }
        Ok((status, body)) => {
            let error = docker::docker_error(status, &body);
            tracing::warn!(container = name, %error, "could not remove the container of the failed deploy");
        }
        Err(error) => {
            tracing::warn!(container = name, %error, "could not remove the container of the failed deploy");
        }
    }
}

pub(crate) async fn container(
    action: &str,
    spec: &AppSpec,
    tail: u32,
    auth: Option<&RegistryAuth>,
) -> AppsResult<Value> {
    let socket = Path::new(docker::SOCKET);
    let t = Duration::from_secs(90);

    match action {
        // Containers keep their files in volumes: nothing to prepare.
        "prepare" => return Ok(json!({ "state": "prepared" })),
        "deploy" => {
            // Refused before anything is written, pulled or stopped.
            deployed_container(socket, spec, t).await?;

            let name = spec.unit();
            write(&spec.env_path(), &spec.env_file(), 0o600)?;
            fetch(socket, &spec.image, auth).await?;

            // An adopted container (D-180) holds the ports and volumes: it
            // stops first, goes once the new one runs, and starts again if
            // the new one fails. Absent (a retried deploy): nothing to do.
            let adopted = Some(spec.adopted_container.as_str()).filter(|c| !c.is_empty() && *c != name);

            if let Some(old) = adopted {
                let _ = change_state(socket, old, "stop", t).await;
            }

            if let Err(e) = create_and_start(spec, &name, t).await {
                if let Some(old) = adopted {
                    let _ = docker::api("POST", &format!("/containers/{old}/start"), None, t).await;
                }

                return Err(e);
            }

            if let Some(old) = adopted
                && let Err(e) = docker::api("DELETE", &format!("/containers/{old}?force=1"), None, t).await
            {
                tracing::warn!(app = %spec.key(), container = old, error = %e, "the adopted container was left in place");
            }
        }
        "start" | "stop" | "restart" => {
            let id = current_container(socket, spec, t).await?.ok_or(AppsError::ContainerNotFound)?;
            change_state(socket, &id, action, t).await?.ok_or(AppsError::ContainerNotFound)?;
        }
        "remove" | "retire" => {
            remove_current(socket, spec, t).await?;
            let _ = std::fs::remove_file(spec.env_path());

            if let Err(e) = crate::apps::secret_files::remove(&crate::apps::secret_files::dir_of(spec)) {
                tracing::warn!(app = %spec.key(), error = %e, "secret files left in place");
            }

            return Ok(json!({ "state": if action == "remove" { "removed" } else { "retired" } }));
        }
        "probe" => {
            let ready = match current_container(socket, spec, t).await {
                Ok(Some(id)) => container_ready(&id).await,
                Ok(None) => Ready::no("the container does not exist"),
                Err(e) => Ready::no(e.to_string()),
            };

            return Ok(probe(spec, ready).await);
        }
        "status" | "logs" => {}
        other => return Err(AppsError::UnknownAction { action: other.to_owned() }),
    }

    // After a deploy the service runs in its own container, no longer in an
    // adopted one.
    let id = if action == "deploy" {
        deployed_container(socket, spec, t).await?
    } else {
        current_container(socket, spec, t).await?
    };

    let found = match &id {
        Some(id) => docker::api("GET", &format!("/containers/{id}/json"), None, t).await?,
        None => None,
    };

    let state = match &found {
        Some(v) => v.pointer("/State/Status").and_then(Value::as_str).unwrap_or("unknown").to_owned(),
        None => "not-deployed".to_owned(),
    };

    let logs = if action == "logs" {
        let id = id.ok_or(AppsError::ContainerNotFound)?;
        Some(docker::logs(&id, tail.clamp(1, 5000)).await?)
    } else {
        None
    };

    // The digest the image resolved to: a release pinned by tag records it,
    // and every other node then pulls exactly that (#73).
    let digest = if action == "deploy" { image_digest(&spec.image).await } else { None };

    // The server goes on watching a new copy that says what it does.
    let program = found.filter(|_| action == "deploy").and_then(|v| container_state(&v).program);

    Ok(json!({
        "state": state,
        "logs": logs,
        "image_digest": digest,
        "program": program,
    }))
}
