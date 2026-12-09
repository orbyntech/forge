//! Native apps under systemd or the helper's supervisor.

use std::path::Path;
use std::process::Stdio;

use forge_catalog::{AppSpec, Runtime};
use serde_json::{Value, json};

use super::*;
use crate::error::{AgentError, AgentResult};

pub(crate) async fn write_native(spec: &AppSpec) -> AgentResult<String> {
    let user = ensure_user(spec).await?;
    let spec = &native_files(spec, &user).await?;
    write_app_env(spec, &user).await?;
    write_launcher(spec, 0)?;
    write(&spec_path(spec), &serde_json::to_string(spec).map_err(AgentError::from)?, 0o600)?;

    if has_systemd() {
        write(&format!("/etc/systemd/system/{}.service", spec.unit()), &spec.service_unit(&user), 0o644)?;
        sh("systemctl", &["daemon-reload"]).await?;
    }

    Ok(user)
}

/// Writes a native service's secret and config files (D-179), or removes
/// its folder when it has none, and returns the spec to store and run:
/// without the values, with [`DIR_ENV`](forge_catalog::secret_files::DIR_ENV)
/// pointing at the folder.
pub(crate) async fn native_files(spec: &AppSpec, user: &str) -> AgentResult<AppSpec> {
    let dir = crate::apps::secret_files::dir_of(spec);
    let mut out = spec.clone();
    out.files.clear();

    if spec.files.is_empty() {
        crate::apps::secret_files::remove(&dir)?;

        return Ok(out);
    }

    let a = account(user).await.ok_or_else(|| AgentError::not_found(format!("account {user} not found")))?;
    let files = spec.files.clone();
    let reader = crate::apps::secret_files::Reader::Native { uid: a.uid, gid: a.gid };
    let target = dir.clone();
    tokio::task::spawn_blocking(move || crate::apps::secret_files::sync(&target, &files, reader))
        .await
        .map_err(AgentError::from)??;
    out.env.push((forge_catalog::secret_files::DIR_ENV.to_owned(), dir.to_string_lossy().into_owned()));

    Ok(out)
}

/// An adopted systemd unit (D-186): Forge starts, stops, restarts, reads
/// and checks it, but never writes, deploys over or removes it. Removing or
/// retiring the service releases the unit as it is.
pub(crate) async fn adopted_native(action: &str, spec: &AppSpec, tail: u32) -> AgentResult<Value> {
    let unit = format!("{}.service", spec.systemd_unit());

    if !has_systemd() {
        return Err(AgentError::unsupported(format!("{unit} is a systemd unit, but this node does not run systemd")));
    }

    match action {
        "start" | "restart" | "stop" => {
            if action != "stop" {
                reset_start_limit(&spec.systemd_unit()).await;
            }

            sh("systemctl", &[action, &unit]).await?;
        }
        "deploy" | "prepare" => {
            return Err(AgentError::invalid(format!(
                "this service adopts {unit}, which Forge does not manage; start, stop or restart it instead"
            )));
        }
        "remove" | "retire" => return Ok(json!({ "state": "released", "unit": unit })),
        "probe" => return Ok(probe(spec, native_ready(spec).await).await),
        "status" | "logs" => {}
        other => return Err(AgentError::invalid(format!("unknown action `{other}`"))),
    }

    let state = native_status(spec).await;
    let logs = if action == "logs" { Some(native_logs(spec, tail).await) } else { None };

    Ok(json!({ "state": state, "logs": logs }))
}

pub(crate) async fn native_status(spec: &AppSpec) -> String {
    if has_systemd() {
        let unit = format!("{}.service", spec.systemd_unit());
        match sh("systemctl", &["is-active", &unit]).await {
            Ok(s) => s.trim().to_owned(),
            Err(e) => e.to_string().rsplit(':').next().unwrap_or("unknown").trim().to_owned(),
        }
    } else if supervised_pid(spec).is_some() {
        "active".into()
    } else {
        "inactive".into()
    }
}

/// Starts the supervisor (no systemd): `forge-agent-helper supervise <spec>` in its own process group.
pub(crate) fn spawn_supervisor(spec: &AppSpec) -> AgentResult<()> {
    if supervised_pid(spec).is_some() {
        return Ok(());
    }

    use std::os::unix::process::CommandExt;
    let exe = std::env::current_exe().map_err(AgentError::from)?;

    // World-readable on purpose: the unprivileged agent's health check reads
    // the PID files. A plain create_dir_all would follow the helper's umask.
    if let Some(parent) = Path::new(SUPERVISE_DIR).parent() {
        mkdir(&parent.to_string_lossy(), 0o755)?;
    }

    mkdir(SUPERVISE_DIR, 0o755)?;
    let child = std::process::Command::new(exe)
        .arg("supervise")
        .arg(spec_path(spec))
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map_err(AgentError::from)?;

    write(&pid_path(spec), &child.id().to_string(), 0o644)
}

pub(crate) async fn stop_supervisor(spec: &AppSpec) {
    if let Some(pid) = supervised_pid(spec) {
        // The supervisor leads its own process group: stop it and the app.
        let _ = sh("kill", &["-TERM", "--", &format!("-{pid}")]).await;
    }

    let _ = std::fs::remove_file(pid_path(spec));
}

pub(crate) async fn native(action: &str, spec: &AppSpec, tail: u32) -> AgentResult<Value> {
    if !spec.adopted_unit.is_empty() {
        return adopted_native(action, spec, tail).await;
    }

    let unit = spec.unit();
    let systemd = has_systemd();
    let mut user = None;

    match action {
        // The account, its folder and its file-explorer store only (F-03):
        // nothing runs and no unit is written. Idempotent.
        "prepare" => user = Some(ensure_user(spec).await?),
        "deploy" => {
            let account = write_native(spec).await?;

            if let Some(a) = &spec.artifact {
                stage(spec, &account, a).await?;
            }

            user = Some(account);

            match (spec.runtime, systemd) {
                (Runtime::Systemd, true) => {
                    sh("systemctl", &["enable", &format!("{unit}.service")]).await?;
                    reset_start_limit(&unit).await;
                    sh("systemctl", &["restart", &format!("{unit}.service")]).await?;
                }
                (Runtime::Systemd, false) => {
                    stop_supervisor(spec).await;
                    spawn_supervisor(spec)?;
                }
                _ => {}
            }
        }
        "start" | "restart" | "stop" => match (spec.runtime, systemd) {
            (_, true) => {
                // An operator's start begins a fresh restart count.
                if action != "stop" {
                    reset_start_limit(&unit).await;
                }

                sh("systemctl", &[action, &format!("{unit}.service")]).await?;
            }
            (Runtime::Systemd, false) => {
                if action != "start" {
                    stop_supervisor(spec).await;
                }

                if action != "stop" {
                    spawn_supervisor(spec)?;
                }
            }
            _ => return Err(AgentError::invalid(format!("`{action}` does not apply to this runtime"))),
        },
        "remove" => {
            if systemd {
                let _ = sh("systemctl", &["disable", "--now", &format!("{unit}.service")]).await;
                let _ = std::fs::remove_file(format!("/etc/systemd/system/{unit}.service"));
                let _ = sh("systemctl", &["daemon-reload"]).await;
            } else {
                stop_supervisor(spec).await;
            }

            let _ = std::fs::remove_file(spec.env_path());

            if let Err(e) = remove_launcher(spec, 0) {
                tracing::warn!(app = %spec.key(), error = %e, "launcher left in place");
            }

            let _ = std::fs::remove_file(spec_path(spec));

            if let Err(e) = crate::apps::secret_files::remove(&crate::apps::secret_files::dir_of(spec)) {
                tracing::warn!(app = %spec.key(), error = %e, "secret files left in place");
            }

            // The file explorer's trash and revisions go with the app (D-083),
            // only when the store is a real folder of this app's account.
            remove_app_store(spec).await;

            // Code and data under /srv/forge/apps are kept.
            return Ok(json!({ "state": "removed" }));
        }
        "retire" => {
            if systemd {
                let _ = sh("systemctl", &["disable", "--now", &format!("{unit}.service")]).await;
                let _ = std::fs::remove_file(format!("/etc/systemd/system/{unit}.service"));
                let _ = sh("systemctl", &["daemon-reload"]).await;
            } else {
                stop_supervisor(spec).await;
            }

            let _ = std::fs::remove_file(spec.env_path());

            if let Err(e) = remove_launcher(spec, 0) {
                tracing::warn!(app = %spec.key(), error = %e, "launcher left in place");
            }

            let _ = std::fs::remove_file(spec_path(spec));

            if let Err(e) = crate::apps::secret_files::remove(&crate::apps::secret_files::dir_of(spec)) {
                tracing::warn!(app = %spec.key(), error = %e, "secret files left in place");
            }

            return Ok(json!({ "state": "retired" }));
        }
        "probe" => return Ok(probe(spec, native_ready(spec).await).await),
        "status" | "logs" => {}
        other => return Err(AgentError::invalid(format!("unknown action `{other}`"))),
    }

    let state = native_status(spec).await;
    let logs = if action == "logs" { Some(native_logs(spec, tail).await) } else { None };

    // `user`: the account the app runs as, for the deploy's audit record.
    Ok(json!({ "state": state, "logs": logs, "user": user }))
}
