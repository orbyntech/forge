//! Compact views of containers: state, summary, inspect (with or without env values), mesh IP and log frames.

use std::time::Duration;

use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};

use super::json_call;

/// CPU percent of one core from a `stats?stream=false` answer.
#[must_use]
pub(crate) fn stats_cpu_percent(s: &Value) -> f64 {
    cpu_percent(s)
}

/// A Forge app container's run state for its health check (D-085): only the
/// short id, whether it runs, Docker's status word and the image
/// `HEALTHCHECK` status (`healthy`, `unhealthy`, `starting` or null). Nothing
/// else (no environment, labels or mounts) leaves the helper.
pub async fn container_state(name: &str) -> AgentResult<Value> {
    if !crate::helper::valid_app_container(name) {
        return Err(AgentError::invalid(format!("`{name}` is not a Forge app container")));
    }

    let v = json_call("GET", &format!("/containers/{name}/json"), Duration::from_secs(5)).await?;

    Ok(state_view(&v))
}

/// The four fields [`container_state`] returns, from Docker's inspect JSON.
#[must_use]
pub fn state_view(v: &Value) -> Value {
    serde_json::json!({
        "id": short(v["Id"].as_str().unwrap_or_default()),
        "running": v.pointer("/State/Running").and_then(Value::as_bool).unwrap_or(false),
        "status": v.pointer("/State/Status").and_then(Value::as_str).unwrap_or_default(),
        "health": v.pointer("/State/Health/Status").and_then(Value::as_str),
    })
}

/// The image `HEALTHCHECK` result in a Docker status line such as
/// `Up 2 minutes (unhealthy)`; empty without one.
#[must_use]
pub fn health_in(status: Option<&str>) -> &'static str {
    let Some(status) = status else { return "" };

    [("(healthy)", "healthy"), ("(unhealthy)", "unhealthy"), ("(health: starting)", "starting")]
        .into_iter()
        .find(|(text, _)| status.contains(text))
        .map_or("", |(_, word)| word)
}

pub(super) fn short(id: &str) -> String {
    id.chars().take(12).collect()
}

/// Demultiplexes Docker's stdout/stderr log stream (non-TTY containers).
pub(crate) fn demux(raw: &[u8]) -> String {
    let mut out = Vec::new();
    let mut i = 0;
    let framed = raw.len() >= 8 && matches!(raw[0], 0..=2) && raw[1..4] == [0, 0, 0];
    if !framed {
        return String::from_utf8_lossy(raw).into_owned();
    }

    while i + 8 <= raw.len() {
        let len = u32::from_be_bytes([raw[i + 4], raw[i + 5], raw[i + 6], raw[i + 7]]) as usize;
        let end = (i + 8 + len).min(raw.len());
        out.extend_from_slice(&raw[i + 8..end]);
        i = end;
    }

    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn summarize(c: &Value) -> Value {
    json!({
        "id": short(c["Id"].as_str().unwrap_or_default()),
        "name": c["Names"][0].as_str().unwrap_or_default().trim_start_matches('/'),
        "image": c["Image"],
        "state": c["State"],
        "status": c["Status"],
        "created": c["Created"],
        "ports": c["Ports"].as_array().map(|ps| ps.iter().filter_map(|p| {
            let private = p["PrivatePort"].as_u64()?;
            Some(match p["PublicPort"].as_u64() {
                Some(public) => format!("{}:{public}->{private}/{}", p["IP"].as_str().unwrap_or("0.0.0.0"), p["Type"].as_str().unwrap_or("tcp")),
                None => format!("{private}/{}", p["Type"].as_str().unwrap_or("tcp")),
            })
        }).collect::<Vec<_>>()).unwrap_or_default(),
        "labels": c["Labels"],
    })
}

pub(super) fn cpu_percent(s: &Value) -> f64 {
    let f = |p: &str| s.pointer(p).and_then(Value::as_f64).unwrap_or(0.0);
    let cpu = f("/cpu_stats/cpu_usage/total_usage") - f("/precpu_stats/cpu_usage/total_usage");
    let sys = f("/cpu_stats/system_cpu_usage") - f("/precpu_stats/system_cpu_usage");
    let n = s.pointer("/cpu_stats/online_cpus").and_then(Value::as_f64).unwrap_or(1.0);
    if sys > 0.0 && cpu > 0.0 { (cpu / sys) * n * 100.0 } else { 0.0 }
}

/// A container's address on the cluster container network (a `forge-forge…`
/// network) from its `NetworkSettings.Networks`; `None` when not attached.
#[must_use]
pub fn mesh_ip(networks: Option<&Value>) -> Option<&str> {
    let nets = networks?.as_object()?;
    let (_, v) = nets.iter().find(|(k, _)| k.starts_with("forge-forge"))?;

    v["IPAddress"].as_str().filter(|ip| !ip.is_empty())
}

/// One mount of a container. `name` is set for named volumes.
fn mount_view(m: &Value) -> Value {
    json!({
        "type": m["Type"],
        "name": m["Name"],
        "source": m["Source"],
        "destination": m["Destination"],
        "mode": m["Mode"],
        "rw": m["RW"],
    })
}

/// The container's IPv4 address on each network it is attached to.
pub(super) fn network_ips(networks: Option<&Value>) -> Vec<Value> {
    let Some(nets) = networks.and_then(Value::as_object) else { return Vec::new() };

    nets.iter()
        .filter_map(|(name, n)| {
            let ip = n["IPAddress"].as_str().filter(|ip| !ip.is_empty())?;

            Some(json!({ "name": name, "ip": ip }))
        })
        .collect()
}

/// The `inspect` answer without environment values: identity, state, ports,
/// mounts, networks, environment *names*, labels. The entrypoint and command
/// stay out: their arguments can carry passwords.
pub(super) fn inspect_view(v: &Value) -> Value {
    let env_keys: Vec<&str> = v
        .pointer("/Config/Env")
        .and_then(Value::as_array)
        .map(|e| e.iter().filter_map(|x| x.as_str()?.split('=').next()).collect())
        .unwrap_or_default();
    json!({
        "id": short(v["Id"].as_str().unwrap_or_default()),
        "name": v["Name"].as_str().unwrap_or_default().trim_start_matches('/'),
        "image": v.pointer("/Config/Image"),
        "state": v["State"],
        "restart_policy": v.pointer("/HostConfig/RestartPolicy/Name"),
        "ports": v.pointer("/NetworkSettings/Ports"),
        "mounts": v["Mounts"].as_array().map(|m| m.iter().map(mount_view).collect::<Vec<_>>()),
        "networks": v.pointer("/NetworkSettings/Networks").and_then(Value::as_object).map(|n| n.keys().cloned().collect::<Vec<_>>()),
        "network_ips": network_ips(v.pointer("/NetworkSettings/Networks")),
        "mesh_ip": mesh_ip(v.pointer("/NetworkSettings/Networks")),
        "env_keys": env_keys,
        "labels": v.pointer("/Config/Labels"),
        "user": v.pointer("/Config/User"),
        "created": v["Created"],
    })
}

/// `[{key, value}]` from Docker's `KEY=VALUE` list (a variable without `=`
/// has an empty value).
pub(super) fn env_values(v: &Value) -> Value {
    Value::Array(
        v.pointer("/Config/Env")
            .and_then(Value::as_array)
            .map(|e| {
                e.iter()
                    .filter_map(Value::as_str)
                    .map(|x| {
                        let (k, val) = x.split_once('=').unwrap_or((x, ""));
                        json!({ "key": k, "value": val })
                    })
                    .collect()
            })
            .unwrap_or_default(),
    )
}
