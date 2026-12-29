//! Container states of the stacks: `ps`, grouping and mesh addresses.

use serde_json::{Value, json};

use super::*;
use crate::error::AgentResult;
use crate::stacks::error::StacksResult;

pub(super) fn summary(status: &[Value]) -> String {
    status
        .iter()
        .map(|s| {
            format!(
                "{}: {} {}",
                s["service"].as_str().unwrap_or("?"),
                s["state"].as_str().unwrap_or("?"),
                s["health"].as_str().unwrap_or("")
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// `docker compose ps --all --format json`, normalized to
/// `[{service, name, state, health, status, ports, image, exit_code}]`.
/// Each row also carries the replica `number` and, when the container is on
/// the cluster container network, its `mesh_ip` (Compose does not report
/// addresses, so they come from the Engine API). A running row carries
/// `started_at` (epoch ms): `status` ("Up 2 seconds") is only true at the
/// moment of the read, so the console computes the uptime from it.
pub(super) async fn ps(project: &str, dir: &str) -> StacksResult<Vec<Value>> {
    let out = compose(project, dir, &["ps", "--all", "--format", "json"], SHORT).await?;
    let mut rows = parse_ps(&out);

    let filters = json!({ "label": [format!("com.docker.compose.project={project}")] }).to_string();
    let path = format!("/containers/json?all=1&filters={}", crate::apps::docker_ops::enc(&filters));
    let containers = crate::apps::docker_ops::get(&path).await?;
    add_mesh_addresses(&mut rows, &containers);
    add_start_times(&mut rows).await;

    Ok(rows)
}

/// Adds `started_at` to each running row from `GET /containers/{name}/json`.
/// A failed inspect leaves the row without it: the console then shows no
/// uptime rather than a wrong one.
async fn add_start_times(rows: &mut [Value]) {
    for row in rows.iter_mut().filter(|r| r["state"].as_str() == Some("running")) {
        let Some(name) = row["name"].as_str() else { continue };
        let path = format!("/containers/{}/json", crate::apps::docker_ops::enc(name));

        match crate::apps::docker_ops::get(&path).await {
            Ok(inspect) => {
                if let Some(ms) = started_at_ms(&inspect) {
                    row["started_at"] = Value::from(ms);
                }
            }
            Err(e) => tracing::debug!(container = name, error = %e, "inspect for the start time failed"),
        }
    }
}

/// `State.StartedAt` of an inspect result as epoch ms; `None` when absent or
/// Docker's zero time (never started).
#[must_use]
pub fn started_at_ms(inspect: &Value) -> Option<i64> {
    let raw = inspect.pointer("/State/StartedAt")?.as_str()?;
    let ns = crate::telemetry::container_telemetry::parse_ts_ns(raw)?;

    Some(ns / 1_000_000).filter(|ms| *ms > 0)
}

/// Every Forge compose container on the node, grouped by its stack label
/// (`<environment>/<stack>`): `{service, name, number, state, health,
/// exit_code, container_id, mesh_ip}` rows, for names that follow replicas between deploys.
pub async fn states() -> AgentResult<Value> {
    let filters = json!({ "label": [forge_catalog::stacks::STACK_LABEL] }).to_string();
    let path = format!("/containers/json?all=1&filters={}", crate::apps::docker_ops::enc(&filters));
    let list = crate::apps::docker_ops::get(&path).await?;

    Ok(group_states(&list))
}

/// Groups `GET /containers/json` rows by stack label (see [`states`]).
#[must_use]
pub fn group_states(list: &Value) -> Value {
    let mut out: std::collections::BTreeMap<String, Vec<Value>> = std::collections::BTreeMap::new();

    for c in list.as_array().into_iter().flatten() {
        let labels = &c["Labels"];
        let Some(stack) = labels[forge_catalog::stacks::STACK_LABEL].as_str() else { continue };

        // A container of `docker compose run` is not a copy of the service.
        if labels["com.docker.compose.oneoff"].as_str().is_some_and(|v| v.eq_ignore_ascii_case("true")) {
            continue;
        }

        let status = c["Status"].as_str().unwrap_or_default();
        let number = labels["com.docker.compose.container-number"].as_str().and_then(|n| n.parse::<u32>().ok());
        let row = json!({
            "service": labels["com.docker.compose.service"],
            "name": c["Names"].get(0).and_then(Value::as_str).map(|n| n.trim_start_matches('/')),
            "number": number,
            "state": c["State"],
            "health": crate::docker::health_in(Some(status)),
            "exit_code": crate::apps::exit_code(status),
            "container_id": c["Id"],
            "mesh_ip": crate::docker::mesh_ip(c.pointer("/NetworkSettings/Networks")),
        });
        out.entry(stack.to_owned()).or_default().push(row);
    }

    json!(out)
}

/// Adds `number` (label `com.docker.compose.container-number`) and
/// `mesh_ip` (the address on a `forge-forge…` network) to each `ps` row,
/// matched by container name. Absent when unknown or not attached.
pub fn add_mesh_addresses(rows: &mut [Value], containers: &Value) {
    let Some(list) = containers.as_array() else { return };

    for c in list {
        let Some(name) = c["Names"].get(0).and_then(Value::as_str).map(|n| n.trim_start_matches('/')) else {
            continue;
        };

        let Some(row) = rows.iter_mut().find(|r| r["name"].as_str() == Some(name)) else { continue };

        let number = c["Labels"]["com.docker.compose.container-number"].as_str().and_then(|n| n.parse::<u32>().ok());

        if let Some(n) = number {
            row["number"] = json!(n);
        }

        if let Some(ip) = crate::docker::mesh_ip(c.pointer("/NetworkSettings/Networks")) {
            row["mesh_ip"] = json!(ip);
        }
    }
}

/// Compose prints a JSON array (older v2) or one object per line (newer).
#[must_use]
pub fn parse_ps(out: &str) -> Vec<Value> {
    let raw: Vec<Value> = match serde_json::from_str::<Value>(out.trim()) {
        Ok(Value::Array(a)) => a,
        Ok(v @ Value::Object(_)) => vec![v],
        _ => out.lines().filter_map(|l| serde_json::from_str(l.trim()).ok()).collect(),
    };

    raw.into_iter()
        .map(|c| {
            json!({
                "service": c["Service"],
                "name": c["Name"],
                "state": c["State"],
                "health": c["Health"],
                "status": c["Status"],
                "image": c["Image"],
                "exit_code": c["ExitCode"],
                "ports": c["Publishers"],
            })
        })
        .collect()
}
