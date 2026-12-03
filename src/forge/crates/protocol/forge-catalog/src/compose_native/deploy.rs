//! The deploy section: placement, resources, restart and update policy, and dependency order.

use std::collections::BTreeSet;

use serde_json::Value;

use crate::container_opts::RestartPolicy;
use crate::swarm_service::{FailureAction, ServiceMode, UpdateOrder, UpdatePolicy};

use super::*;

pub(crate) fn deploy(
    v: &Value,
    path: &str,
    spec: &mut NativeSpec,
    orch: &mut Orchestration,
    has_restart: bool,
) -> Res<()> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping"))?;
    let mut replicas = None;

    for (k, x) in m {
        let p = format!("{path}.{k}");

        match k.as_str() {
            "mode" => {
                orch.mode = match string(x, &p)?.as_str() {
                    "replicated" => ServiceMode::Replicated,
                    "global" => ServiceMode::Global,
                    _ => return Err(err(&p, "replicated or global")),
                };
            }
            "replicas" => {
                let n = uint(x, &p)?;

                if !(1..=1000).contains(&n) {
                    return Err(err(&p, "1 to 1000 nodes (one copy per node; remove the service to stop it)"));
                }

                replicas = Some(n);
            }
            "placement" => placement(x, &p, orch)?,
            "resources" => resources(x, &p, spec, orch)?,
            "restart_policy" => {
                if has_restart {
                    return Err(err(&p, "set restart or deploy.restart_policy, not both"));
                }

                (spec.options.restart_policy, spec.options.restart_max_attempts) = restart_policy(x, &p)?;
            }
            "update_config" => orch.update = Some(update_policy(x, &p)?),
            "rollback_config" => orch.rollback = Some(update_policy(x, &p)?),
            "endpoint_mode" => {
                return Err(err(
                    &p,
                    "Forge has no virtual IPs or DNS round-robin: the cluster DNS name reaches the service",
                ));
            }
            "labels" => return Err(err(&p, "deploy.labels are Swarm service labels; use labels")),
            _ => return Err(err(&p, "unknown key; see the services file reference")),
        }
    }

    if let Some(n) = replicas {
        if orch.mode == ServiceMode::Global {
            return Err(err(
                &format!("{path}.replicas"),
                "a global service runs on every eligible node; remove replicas",
            ));
        }

        orch.replicas = n;
    }

    Ok(())
}

pub(crate) fn placement(v: &Value, path: &str, orch: &mut Orchestration) -> Res<()> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping"))?;

    for (k, x) in m {
        let p = format!("{path}.{k}");

        match k.as_str() {
            "constraints" => {
                for (i, c) in strings(x, &p)?.iter().enumerate() {
                    constraint(c, &format!("{p}[{i}]"), orch)?;
                }
            }
            "preferences" => {
                for (i, e) in list(x, &p)?.iter().enumerate() {
                    let ep = format!("{p}[{i}]");
                    let spread = e.get("spread").filter(|_| e.as_object().is_some_and(|o| o.len() == 1));
                    let key = spread
                        .map(|s| string(s, &format!("{ep}.spread")))
                        .transpose()?
                        .and_then(|s| s.strip_prefix("node.labels.").map(str::to_owned))
                        .ok_or_else(|| err(&ep, "only `spread: node.labels.<key>` is supported"))?;

                    if orch.spread.replace(key).is_some() {
                        return Err(err(&ep, "spread over one tag key at most"));
                    }
                }
            }
            "max_replicas_per_node" => {
                if uint(x, &p)? != 1 {
                    return Err(err(&p, "only 1: Forge runs one copy of a service per node"));
                }
            }
            _ => return Err(err(&p, "unknown key; see the services file reference")),
        }
    }

    Ok(())
}

pub(crate) fn constraint(c: &str, path: &str, orch: &mut Orchestration) -> Res<()> {
    if c.contains("!=") {
        return Err(err(path, "only == constraints are supported"));
    }

    let (lhs, rhs) = c.split_once("==").ok_or_else(|| err(path, "`<field> == <value>`"))?;
    let (lhs, rhs) = (lhs.trim(), rhs.trim());

    if rhs.is_empty() {
        return Err(err(path, "a value is required"));
    }

    if lhs == "node.hostname" || lhs == "node.id" {
        if !orch.nodes.iter().any(|n| n == rhs) {
            orch.nodes.push(rhs.to_owned());
        }

        return Ok(());
    }

    let key = lhs
        .strip_prefix("node.labels.")
        .filter(|k| !k.is_empty())
        .ok_or_else(|| err(path, "only node.hostname, node.id and node.labels.<key> constraints are supported"))?;

    if orch.node_tags.insert(key.to_owned(), rhs.to_owned()).is_some() {
        return Err(err(path, format!("node.labels.{key} is constrained twice")));
    }

    Ok(())
}

pub(crate) fn resources(v: &Value, path: &str, spec: &mut NativeSpec, orch: &mut Orchestration) -> Res<()> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping"))?;

    for (k, x) in m {
        let p = format!("{path}.{k}");
        let r = x.as_object().ok_or_else(|| err(&p, "a mapping"))?;

        let limits = match k.as_str() {
            "limits" => true,
            "reservations" => false,
            _ => return Err(err(&p, "unknown key; see the services file reference")),
        };

        for (rk, rv) in r {
            let rp = format!("{p}.{rk}");

            match (rk.as_str(), limits) {
                ("cpus", true) => spec.cpu_millis = cpus(rv, &rp)?,
                ("memory", true) => spec.memory_mb = memory_mb(rv, &rp)?,
                ("cpus", false) => orch.reserve_cpu_millis = cpus(rv, &rp)?,
                ("memory", false) => orch.reserve_memory_mb = memory_mb(rv, &rp)?,
                _ => return Err(err(&rp, "unknown key; see the services file reference")),
            }
        }
    }

    Ok(())
}

pub(crate) fn restart(v: &Value, path: &str) -> Res<(Option<RestartPolicy>, u32)> {
    let s = string(v, path)?;

    let parsed = match s.as_str() {
        "no" => (RestartPolicy::No, 0),
        "always" => (RestartPolicy::Always, 0),
        "unless-stopped" => (RestartPolicy::UnlessStopped, 0),
        "on-failure" => (RestartPolicy::OnFailure, 0),
        other => match other.strip_prefix("on-failure:").and_then(|n| n.parse::<u32>().ok()) {
            Some(n) => (RestartPolicy::OnFailure, n),
            None => return Err(err(path, "no, always, unless-stopped, on-failure or on-failure:<n>")),
        },
    };

    Ok((Some(parsed.0), parsed.1))
}

pub(crate) fn restart_policy(v: &Value, path: &str) -> Res<(Option<RestartPolicy>, u32)> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping"))?;
    let mut policy = RestartPolicy::Always;
    let mut attempts = 0;

    for (k, x) in m {
        let p = format!("{path}.{k}");

        match k.as_str() {
            "condition" => {
                policy = match string(x, &p)?.as_str() {
                    "none" => RestartPolicy::No,
                    "on-failure" => RestartPolicy::OnFailure,
                    "any" => RestartPolicy::Always,
                    _ => return Err(err(&p, "none, on-failure or any")),
                };
            }
            "max_attempts" => attempts = uint(x, &p)?,
            "delay" | "window" => {
                return Err(err(&p, "not supported: Docker's restart policy on a node has no delay or window"));
            }
            _ => return Err(err(&p, "unknown key; see the services file reference")),
        }
    }

    if attempts > 0 && policy != RestartPolicy::OnFailure {
        return Err(err(&format!("{path}.max_attempts"), "applies to condition: on-failure only"));
    }

    Ok((Some(policy), attempts))
}

pub(crate) fn update_policy(v: &Value, path: &str) -> Res<UpdatePolicy> {
    let m = v.as_object().ok_or_else(|| err(path, "a mapping"))?;
    let mut u = UpdatePolicy::default();

    for (k, x) in m {
        let p = format!("{path}.{k}");

        match k.as_str() {
            "parallelism" => u.parallelism = uint(x, &p)?,
            "delay" => u.delay_secs = duration_secs(x, &p)?,
            "monitor" => u.monitor_secs = duration_secs(x, &p)?,
            "order" => {
                u.order = match string(x, &p)?.as_str() {
                    "start-first" => UpdateOrder::StartFirst,
                    "stop-first" => UpdateOrder::StopFirst,
                    _ => return Err(err(&p, "start-first or stop-first")),
                };
            }
            "failure_action" => {
                u.failure_action = match string(x, &p)?.as_str() {
                    "rollback" => FailureAction::Rollback,
                    "pause" => FailureAction::Pause,
                    "continue" => FailureAction::Continue,
                    _ => return Err(err(&p, "rollback, pause or continue")),
                };
            }
            "max_failure_ratio" => {
                #[allow(clippy::cast_possible_truncation, reason = "a ratio between 0 and 1")]
                let r = x.as_f64().filter(|r| (0.0..=1.0).contains(r)).ok_or_else(|| err(&p, "a number from 0 to 1"))?
                    as f32;
                u.max_failure_ratio = r;
            }
            _ => return Err(err(&p, "unknown key; see the services file reference")),
        }
    }

    Ok(u)
}

pub(crate) fn depends_on(v: &Value, path: &str) -> Res<Vec<String>> {
    match v {
        Value::Object(m) => {
            let mut out = Vec::new();

            for (name, cond) in m {
                let p = format!("{path}.{name}");

                if let Some(c) = cond.as_object() {
                    for (k, x) in c {
                        let ok = k == "condition"
                            && matches!(
                                x.as_str(),
                                Some("service_started" | "service_healthy" | "service_completed_successfully")
                            );

                        if !ok {
                            return Err(err(
                                &format!("{p}.{k}"),
                                "only condition (service_started, service_healthy or service_completed_successfully)",
                            ));
                        }
                    }
                } else if !cond.is_null() {
                    return Err(err(&p, "a mapping with condition"));
                }

                out.push(name.clone());
            }

            Ok(out)
        }
        _ => strings(v, path),
    }
}

/// Orders services so each comes after the ones it depends on; refuses
/// unknown names and cycles.
pub(crate) fn dependency_order(services: Vec<FileService>) -> Res<Vec<FileService>> {
    let names: BTreeSet<String> = services.iter().map(|s| s.name.clone()).collect();

    for s in &services {
        for d in &s.orchestration.depends_on {
            if !names.contains(d) {
                return Err(err(&format!("services.{}.depends_on", s.name), format!("no service `{d}` in this file")));
            }
        }
    }

    let mut done: BTreeSet<String> = BTreeSet::new();
    let mut out = Vec::with_capacity(services.len());
    let mut rest = services;

    while !rest.is_empty() {
        let (ready, waiting): (Vec<FileService>, Vec<FileService>) =
            rest.into_iter().partition(|s| s.orchestration.depends_on.iter().all(|d| done.contains(d)));

        if ready.is_empty() {
            let first = waiting.first().map(|s| s.name.clone()).unwrap_or_default();

            return Err(err(&format!("services.{first}.depends_on"), "the services depend on each other in a cycle"));
        }

        for s in ready {
            done.insert(s.name.clone());
            out.push(s);
        }

        rest = waiting;
    }

    Ok(out)
}
