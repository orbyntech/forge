//! Compact views of images, volumes, networks, events and disk usage.

use forge_catalog::docker_ops::network_protected;
use serde_json::{Value, json};

use super::MAX_EVENTS;

/// Whether `event` is a step of a command run in a container: health checks
/// make three each time, which would hide everything else.
pub(crate) fn is_exec(event: &Value) -> bool {
    event["Action"].as_str().is_some_and(|a| a.starts_with("exec_"))
}

/// One Docker event as Forge reports it.
pub(crate) fn event_view(e: &Value) -> Value {
    // Docker sends both as text: the signal of a `kill`, the exit code of a `die`.
    let number = |key: &str| e["Actor"]["Attributes"][key].as_str().and_then(|s| s.parse::<i64>().ok());

    json!({
        "time": e["time"], "type": e["Type"], "action": e["Action"],
        "id": e["Actor"]["ID"].as_str().map(|s| s.chars().take(12).collect::<String>()),
        "name": e["Actor"]["Attributes"]["name"],
        "signal": number("signal"), "exit_code": number("exitCode"),
    })
}

/// The newest events, compact, newest first.
pub(crate) fn event_lines(text: &str) -> Vec<Value> {
    let mut out: Vec<Value> = text
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|e| !is_exec(e))
        .map(|e| event_view(&e))
        .collect();
    out.reverse();
    out.truncate(MAX_EVENTS);

    out
}

fn short(id: &str) -> String {
    id.trim_start_matches("sha256:").chars().take(12).collect()
}

pub(crate) fn image_view(i: &Value) -> Value {
    json!({
        "id": short(i["Id"].as_str().unwrap_or_default()),
        "full_id": i["Id"],
        "tags": i["RepoTags"],
        "digests": i["RepoDigests"],
        "size": i["Size"],
        "created": i["Created"],
        "containers": i["Containers"],
        "dangling": i["RepoTags"].as_array().is_none_or(|t| t.is_empty() || t.iter().all(|x| x == "<none>:<none>")),
    })
}

/// An image's details: no environment *values* (build-time secrets end up
/// there); the control plane adds them for callers allowed to read them.
pub(crate) fn image_detail(i: &Value) -> Value {
    let c = &i["Config"];
    let env: Vec<Value> = c["Env"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|e| e.as_str())
        .map(|e| {
            let (k, v) = e.split_once('=').unwrap_or((e, ""));
            json!({ "key": k, "value": v })
        })
        .collect();

    json!({
        "id": short(i["Id"].as_str().unwrap_or_default()),
        "full_id": i["Id"], "tags": i["RepoTags"], "digests": i["RepoDigests"],
        "created": i["Created"], "size": i["Size"], "architecture": i["Architecture"], "os": i["Os"],
        "author": i["Author"], "entrypoint": c["Entrypoint"], "cmd": c["Cmd"], "working_dir": c["WorkingDir"],
        "user": c["User"], "exposed_ports": c["ExposedPorts"], "volumes": c["Volumes"], "labels": c["Labels"],
        "env": env,
        "layers": i["RootFS"]["Layers"].as_array().map_or(0, Vec::len),
    })
}

/// One layer of an image's history.
pub(crate) fn history_view(l: &Value) -> Value {
    json!({ "created": l["Created"], "created_by": l["CreatedBy"], "size": l["Size"], "tags": l["Tags"], "comment": l["Comment"] })
}

/// Containers (names) using each named volume; Swarm task containers
/// count, so the list shows which services keep data on this node.
pub(crate) fn volume_users(containers: &Value) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut out: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();

    for c in containers.as_array().into_iter().flatten() {
        let name = c["Names"][0].as_str().unwrap_or_default().trim_start_matches('/').to_owned();

        for m in c["Mounts"].as_array().into_iter().flatten().filter(|m| m["Type"] == "volume") {
            if let Some(v) = m["Name"].as_str() {
                out.entry(v.to_owned()).or_default().push(name.clone());
            }
        }
    }

    out
}

/// Containers (names) using each image, keyed by full image id; stopped
/// containers count, as Docker refuses to remove their image too.
pub(crate) fn image_users(containers: &Value) -> std::collections::BTreeMap<String, Vec<String>> {
    let mut out: std::collections::BTreeMap<String, Vec<String>> = std::collections::BTreeMap::new();

    for c in containers.as_array().into_iter().flatten() {
        let name = c["Names"][0].as_str().unwrap_or_default().trim_start_matches('/').to_owned();

        if let Some(id) = c["ImageID"].as_str() {
            out.entry(id.to_owned()).or_default().push(name);
        }
    }

    out
}

pub(crate) fn volume_view(v: &Value) -> Value {
    json!({
        "name": v["Name"], "driver": v["Driver"], "mountpoint": v["Mountpoint"], "scope": v["Scope"],
        "created": v["CreatedAt"], "labels": v["Labels"],
        "managed": v["Labels"]["forge.managed"] == "true",
    })
}

pub(crate) fn network_view(n: &Value) -> Value {
    let name = n["Name"].as_str().unwrap_or_default();
    json!({
        "id": short(n["Id"].as_str().unwrap_or_default()),
        "name": name, "driver": n["Driver"], "scope": n["Scope"],
        "internal": n["Internal"], "attachable": n["Attachable"],
        "subnets": n["IPAM"]["Config"].as_array().map(|c| c.iter().filter_map(|x| x["Subnet"].as_str()).collect::<Vec<_>>()),
        "containers": n["Containers"].as_object().map_or(0, serde_json::Map::len),
        "protected": network_protected(name) || n["Labels"]["forge.managed"] == "true",
    })
}

pub(crate) fn disk_usage(df: &Value) -> Value {
    let sum = |key: &str, field: &str| {
        df[key].as_array().map_or(0, |a| a.iter().filter_map(|x| x[field].as_i64()).sum::<i64>())
    };
    json!({
        "images": { "count": df["Images"].as_array().map_or(0, Vec::len), "bytes": sum("Images", "Size") },
        "containers": { "count": df["Containers"].as_array().map_or(0, Vec::len), "bytes": sum("Containers", "SizeRw") },
        "volumes": { "count": df["Volumes"].as_array().map_or(0, Vec::len), "bytes": df["Volumes"].as_array().map_or(0, |a| a.iter().filter_map(|v| v["UsageData"]["Size"].as_i64()).filter(|n| *n > 0).sum::<i64>()) },
        "build_cache": { "count": df["BuildCache"].as_array().map_or(0, Vec::len), "bytes": sum("BuildCache", "Size") },
    })
}
