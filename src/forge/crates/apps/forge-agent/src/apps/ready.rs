//! Readiness and health probes.

use std::time::Duration;

use forge_catalog::AppSpec;
use serde_json::{Value, json};

use crate::docker;

use super::*;

/// The default check of a container copy: running, and not unhealthy by
/// its image HEALTHCHECK.
pub(crate) async fn container_ready(name: &str) -> (bool, String) {
    match docker::api("GET", &format!("/containers/{name}/json"), None, Duration::from_secs(10)).await {
        Ok(Some(v)) => {
            let running = v.pointer("/State/Running").and_then(Value::as_bool).unwrap_or(false);
            let health = v.pointer("/State/Health/Status").and_then(Value::as_str).unwrap_or("");

            if !running {
                let s = v.pointer("/State/Status").and_then(Value::as_str).unwrap_or("not running");
                (false, format!("the container is {s}"))
            } else if health == "unhealthy" || health == "starting" {
                (false, format!("the image HEALTHCHECK reports {health}"))
            } else {
                (true, String::new())
            }
        }
        Ok(None) => (false, "the container does not exist".into()),
        Err(e) => (false, e.to_string()),
    }
}

/// The default check of a native copy: the unit (or supervised process) is
/// active, and its port accepts connections when it declares one.
pub(crate) async fn native_ready(spec: &AppSpec) -> (bool, String) {
    let state = native_status(spec).await;
    if state != "active" {
        return (false, format!("{} is {state}", spec.systemd_unit()));
    }

    if let Some(port) = spec.listen_port {
        let addr = std::net::SocketAddr::from(([127, 0, 0, 1], port));
        match tokio::time::timeout(Duration::from_secs(2), tokio::net::TcpStream::connect(addr)).await {
            Ok(Ok(_)) => {}
            Ok(Err(e)) => return (false, format!("port {port}: {e}")),
            Err(_) => return (false, format!("port {port}: no answer within 2 s")),
        }
    }

    (true, String::new())
}

/// One readiness probe of a copy (#73): the default check, then each
/// required HTTP and TCP readiness check of the workload. Checks that run
/// code, reach another host or send vault-backed headers are left to the
/// node's regular health runner and listed as skipped.
pub(crate) async fn probe(spec: &AppSpec, default: (bool, String)) -> Value {
    use forge_catalog::health::Probe;
    let mut checks = vec![json!({ "name": "default", "ok": default.0, "detail": default.1 })];
    let mut ready = default.0;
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

    json!({ "ready": ready, "checks": checks })
}
