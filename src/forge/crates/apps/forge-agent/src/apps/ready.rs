//! Readiness and health probes.

use std::time::Duration;

use forge_catalog::AppSpec;
use serde_json::{Value, json};

use crate::docker;

use super::*;

/// What the default check says about a copy.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Ready {
    /// Why it is not ready; `None` when it is.
    pub(crate) failing: Option<String>,
    /// Names this start of its program: another value means that it
    /// restarted. `None` when the node cannot tell.
    pub(crate) run: Option<String>,
}

impl Ready {
    pub(crate) fn no(why: impl Into<String>) -> Self {
        Self { failing: Some(why.into()), run: None }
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

    // Docker calls a container that waits for its next restart running too.
    let failing = if state["Restarting"] == true {
        Some(format!("the container keeps ending and restarting (exit code {}); see its logs", state["ExitCode"]))
    } else if state["Running"] != true {
        Some(format!("the container is {}", state["Status"].as_str().unwrap_or("not running")))
    } else if health == "unhealthy" || health == "starting" {
        Some(format!("the image HEALTHCHECK reports {health}"))
    } else {
        None
    };

    Ready { failing, run: state["StartedAt"].as_str().map(str::to_owned) }
}

/// The default check of a native copy: the unit (or supervised process) is
/// active, and its port accepts connections when it declares one.
pub(crate) async fn native_ready(spec: &AppSpec) -> Ready {
    // Asked first: a restart after it shows up with the next probe.
    let run = invocation(spec).await;
    let state = native_status(spec).await;
    if state != "active" {
        return Ready::no(format!("{} is {state}", spec.systemd_unit()));
    }

    if let Some(port) = spec.listen_port {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        match tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect(addr)).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return Ready::no(format!("port {port}: {e}")),
            Err(_) => return Ready::no(format!("port {port}: no answer within 2 s")),
        }
    }

    Ready { failing: None, run }
}

/// What systemd names the unit's current start by; `None` without systemd,
/// or when it does not say.
async fn invocation(spec: &AppSpec) -> Option<String> {
    if !has_systemd() {
        return None;
    }

    let unit = format!("{}.service", spec.systemd_unit());

    // No answer means only that a restart cannot be told; the state is asked next.
    let id = sh("systemctl", &["show", "--property=InvocationID", "--value", &unit]).await.ok()?;

    Some(id.trim().to_owned()).filter(|id| !id.is_empty())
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

    json!({ "ready": ready, "checks": checks, "run": default.run })
}
