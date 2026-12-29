//! Readiness and health probes.

use std::time::Duration;

use forge_catalog::AppSpec;
use forge_catalog::deploy::Program;
use serde_json::{Value, json};

use crate::docker;

use super::*;

/// What the default check says about a copy.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ready {
    /// Why it is not ready; `None` when it is.
    pub(crate) failing: Option<String>,
    /// What its program is doing; `None` when the node cannot tell.
    pub(crate) program: Option<Program>,
}

impl Ready {
    pub(crate) fn no(why: impl Into<String>) -> Self {
        Self { failing: Some(why.into()), program: None }
    }
}

/// The default check of a container copy: running, not between two
/// restarts, and not unhealthy by its image HEALTHCHECK.
pub(crate) async fn container_ready(name: &str) -> Ready {
    match docker::api("GET", &format!("/containers/{name}/json"), None, Duration::from_secs(10)).await {
        Ok(Some(v)) => container_state(&v),
        Ok(None) => Ready::no("the container does not exist"),
        Err(e) => Ready::no(e.to_string()),
    }
}

/// [`container_ready`] from Docker's description of the container.
pub(crate) fn container_state(v: &Value) -> Ready {
    let state = &v["State"];
    let health = state["Health"]["Status"].as_str().unwrap_or("");
    let exit_code = state["ExitCode"].as_i64().unwrap_or(0);

    // Docker calls a container that waits for its next restart running too.
    let program = if state["Restarting"] == true {
        Program::Restarting { exit_code }
    } else if state["Running"] == true {
        Program::Running { run: state["StartedAt"].as_str().map(str::to_owned) }
    } else {
        Program::Ended { exit_code }
    };

    let failing = match &program {
        Program::Restarting { exit_code } => {
            Some(format!("the container keeps ending and restarting (exit code {exit_code}); see its logs"))
        }
        Program::Ended { .. } => {
            Some(format!("the container is {}", state["Status"].as_str().unwrap_or("not running")))
        }
        Program::Running { .. } if health == "unhealthy" || health == "starting" => {
            Some(format!("the image HEALTHCHECK reports {health}"))
        }
        Program::Running { .. } => None,
    };

    Ready { failing, program: Some(program) }
}

/// The default check of a native copy: the unit (or supervised process) is
/// active, and its port accepts connections when it declares one.
pub(crate) async fn native_ready(spec: &AppSpec) -> Ready {
    // Asked first: a restart after it shows up with the next probe.
    let program = native_program(spec).await;

    Ready { failing: native_failing(spec).await, program }
}

/// Why a native copy is not ready.
async fn native_failing(spec: &AppSpec) -> Option<String> {
    let state = native_status(spec).await;
    if state != "active" {
        return Some(format!("{} is {state}", spec.systemd_unit()));
    }

    let port = spec.listen_port?;
    let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));

    match tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect(addr)).await {
        Ok(Ok(_)) => None,
        Ok(Err(e)) => Some(format!("port {port}: {e}")),
        Err(_) => Some(format!("port {port}: no answer within 2 s")),
    }
}

/// What the unit's program is doing; `None` without systemd, or when it does
/// not say.
pub(crate) async fn native_program(spec: &AppSpec) -> Option<Program> {
    if !has_systemd() {
        return None;
    }

    let unit = format!("{}.service", spec.systemd_unit());

    // No answer means only that a restart cannot be told; the state is asked apart.
    let shown = sh("systemctl", &["show", "--property=ActiveState,SubState,InvocationID,ExecMainStatus", &unit]).await;

    unit_program(&shown.ok()?)
}

/// [`native_program`] from the `KEY=value` lines of `systemctl show`.
pub(crate) fn unit_program(shown: &str) -> Option<Program> {
    let of = |key: &str| shown.lines().find_map(|l| l.strip_prefix(key)?.strip_prefix('=')).map(str::trim);
    let exit_code = of("ExecMainStatus").and_then(|c| c.parse().ok()).unwrap_or(0);

    Some(match (of("ActiveState")?, of("SubState")?) {
        ("activating", "auto-restart" | "auto-restart-queued") => Program::Restarting { exit_code },
        // Failed is never a good end, also when the last run ended with 0.
        ("failed", _) => Program::Ended { exit_code: exit_code.max(1) },
        ("inactive", _) => Program::Ended { exit_code: 0 },
        _ => Program::Running { run: of("InvocationID").filter(|id| !id.is_empty()).map(str::to_owned) },
    })
}

/// One readiness probe of a copy (#73): the default check, then each
/// required HTTP and TCP readiness check of the workload. Checks that run
/// code, reach another host or send vault-backed headers are left to the
/// node's regular health runner and listed as skipped.
pub(crate) async fn probe(spec: &AppSpec, default: Ready) -> Value {
    use forge_catalog::health::Probe;
    let mut ready = default.failing.is_none();
    let detail = default.failing.as_deref().unwrap_or("");
    let mut checks = vec![json!({ "name": "default", "ok": ready, "detail": detail })];
    let published = forge_catalog::health::published_addresses(&spec.ports);

    if let Some(policy) = &spec.health {
        for c in policy.readiness.iter().filter(|c| c.enabled) {
            let skip = match &c.probe {
                Probe::Http(h) => {
                    !forge_catalog::health::workload_host(&h.host) || h.headers.iter().any(|x| x.secret.is_some())
                }
                Probe::Tcp(t) => !forge_catalog::health::workload_host(&t.host),
                Probe::Exec(_) | Probe::Shell(_) => true,
            };

            if skip {
                checks.push(json!({ "name": c.name, "ok": null, "detail": "checked by the node's health runner" }));
                continue;
            }

            let timeout = Duration::from_secs(u64::from(c.timeout_secs.max(1)));
            let ctx = crate::health::probe::Context { published: Some(&published), ..Default::default() };
            let o = crate::health::probe::run(&c.probe, timeout, ctx).await;
            let ok = o.verdict == crate::health::probe::Verdict::Pass;
            if c.required && !ok {
                ready = false;
            }

            checks.push(json!({ "name": c.name, "ok": ok, "required": c.required, "detail": o.detail }));
        }
    }

    let run = default.program.as_ref().and_then(Program::run);

    json!({ "ready": ready, "checks": checks, "run": run, "program": default.program })
}
