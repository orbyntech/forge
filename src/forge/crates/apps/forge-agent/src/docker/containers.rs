//! The closed set of container operations the helper runs ([`ContainerOp`]).

use std::time::Duration;

use serde_json::{Value, json};

use crate::error::{AgentError, AgentResult};
use crate::helper::ContainerOp;

use super::{LOG_LIMIT, call, cpu_percent, demux, docker_error, env_values, inspect_view, json_call, short, summarize};

/// Stats calls in flight at once for a `runtime` operation: each waits about
/// a second for Docker's second CPU sample.
const RUNTIME_STATS_AT_ONCE: usize = 8;

/// Addresses and resources of `ids` (names or ids): one container list for
/// the addresses, then a bounded number of stats calls for the running ones.
/// A container that is not running gets `running: false` and no stats.
pub(super) async fn runtime(ids: &[String]) -> AgentResult<Value> {
    const QUICK: Duration = Duration::from_secs(30);

    let list = json_call("GET", "/containers/json", QUICK).await?;
    let running: Vec<&Value> = list.as_array().map(|a| a.iter().collect()).unwrap_or_default();
    let find = |want: &str| {
        running.iter().copied().find(|c| {
            c["Id"].as_str().is_some_and(|i| i == want || i.starts_with(want))
                || c["Names"].as_array().is_some_and(|n| n.iter().any(|x| x.as_str() == Some(&format!("/{want}"))))
        })
    };

    let mut out = Vec::with_capacity(ids.len());
    let mut wanted = Vec::new();

    for id in ids {
        let Some(c) = find(id) else {
            out.push(json!({ "id": id, "running": false }));
            continue;
        };

        let networks: Vec<Value> = c
            .pointer("/NetworkSettings/Networks")
            .and_then(Value::as_object)
            .map(|n| {
                n.iter()
                    .filter_map(|(name, v)| {
                        let ip = v["IPAddress"].as_str().filter(|ip| !ip.is_empty())?;
                        Some(json!({ "name": name, "ip": ip }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        wanted.push((id.clone(), networks));
    }

    for chunk in wanted.chunks(RUNTIME_STATS_AT_ONCE) {
        let mut set = tokio::task::JoinSet::new();

        for (i, (id, _)) in chunk.iter().enumerate() {
            let id = id.clone();
            set.spawn(
                async move { (i, json_call("GET", &format!("/containers/{id}/stats?stream=false"), QUICK).await) },
            );
        }

        let mut stats = vec![None; chunk.len()];

        while let Some(done) = set.join_next().await {
            let (i, s) = done?;

            // One container's stats failing (it just stopped) leaves only its numbers out.
            stats[i] = s.ok();
        }

        for ((id, networks), s) in chunk.iter().zip(stats) {
            let mut row = json!({ "id": id, "running": true, "network_ips": networks });

            if let Some(s) = s {
                row["cpu_percent"] = json!((cpu_percent(&s) * 10.0).round() / 10.0);
                row["memory_bytes"] = s.pointer("/memory_stats/usage").cloned().unwrap_or(Value::Null);
                row["memory_limit"] = s.pointer("/memory_stats/limit").cloned().unwrap_or(Value::Null);
            }

            out.push(row);
        }
    }

    Ok(Value::Array(out))
}

/// Runs one validated operation.
pub async fn run(op: &ContainerOp) -> AgentResult<Value> {
    const QUICK: Duration = Duration::from_secs(30);

    match op {
        ContainerOp::Info => {
            let v = json_call("GET", "/info", QUICK).await?;
            Ok(json!({
                "version": v["ServerVersion"], "containers": v["Containers"], "running": v["ContainersRunning"],
                "images": v["Images"], "swarm": v.pointer("/Swarm/LocalNodeState"), "cpus": v["NCPU"], "memory": v["MemTotal"],
            }))
        }
        ContainerOp::List => {
            let v = json_call("GET", "/containers/json?all=1", QUICK).await?;
            Ok(Value::Array(v.as_array().map(|a| a.iter().map(summarize).collect()).unwrap_or_default()))
        }
        ContainerOp::Images => {
            let v = json_call("GET", "/images/json", QUICK).await?;
            Ok(Value::Array(
                v.as_array()
                    .map(|a| {
                        a.iter()
                            .map(|i| json!({ "id": short(i["Id"].as_str().unwrap_or_default().trim_start_matches("sha256:")), "tags": i["RepoTags"], "size": i["Size"], "created": i["Created"] }))
                            .collect()
                    })
                    .unwrap_or_default(),
            ))
        }
        ContainerOp::Inspect { id, reveal_env } => {
            let v = json_call("GET", &format!("/containers/{id}/json"), QUICK).await?;
            let mut out = inspect_view(&v);

            // Environment *values* only on request: they often carry secrets.
            if *reveal_env {
                out["env"] = env_values(&v);
            }

            Ok(out)
        }
        ContainerOp::Start { id } | ContainerOp::Stop { id } | ContainerOp::Restart { id } => {
            let verb = match op {
                ContainerOp::Start { .. } => "start",
                ContainerOp::Stop { .. } => "stop",
                _ => "restart",
            };

            json_call("POST", &format!("/containers/{id}/{verb}"), Duration::from_secs(90)).await?;
            Ok(json!({ "id": id, "done": verb }))
        }
        ContainerOp::Remove { id } => {
            json_call("DELETE", &format!("/containers/{id}?force=1"), Duration::from_secs(90)).await?;
            Ok(json!({ "id": id, "done": "remove" }))
        }
        ContainerOp::Logs { id, tail, since } => {
            // `since` was validated as a decimal Unix time.
            let window = since.as_deref().map(|s| format!("&since={s}")).unwrap_or_default();
            let (status, body) = call(
                "GET",
                &format!("/containers/{id}/logs?stdout=1&stderr=1&timestamps=1&tail={tail}{window}"),
                QUICK,
            )
            .await?;

            if status != 200 {
                return Err(docker_error(status, &body));
            }

            let mut text = demux(&body);
            if text.len() > LOG_LIMIT {
                let mut cut = text.len() - LOG_LIMIT;

                while !text.is_char_boundary(cut) {
                    cut += 1;
                }

                text = text[cut..].to_owned();
            }

            Ok(json!({ "id": id, "logs": text }))
        }
        ContainerOp::Stats { id } => {
            let s = json_call("GET", &format!("/containers/{id}/stats?stream=false"), QUICK).await?;
            Ok(json!({
                "id": id,
                "cpu_percent": (cpu_percent(&s) * 10.0).round() / 10.0,
                "memory_bytes": s.pointer("/memory_stats/usage"),
                "memory_limit": s.pointer("/memory_stats/limit"),
                "pids": s.pointer("/pids_stats/current"),
            }))
        }
        ContainerOp::Runtime { ids } => runtime(ids).await,
        ContainerOp::Pull { image } => {
            let (name, tag) = match image.rsplit_once(':') {
                Some((n, t)) if !t.contains('/') => (n, t),
                _ => (image.as_str(), "latest"),
            };

            let (status, body) =
                call("POST", &format!("/images/create?fromImage={name}&tag={tag}"), Duration::from_secs(20 * 60))
                    .await?;

            if status != 200 {
                return Err(docker_error(status, &body));
            }

            // The body is a JSON-lines progress stream; an error can arrive mid-stream.
            let text = String::from_utf8_lossy(&body);
            if let Some(err) = text
                .lines()
                .filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .find_map(|v| v["error"].as_str().map(str::to_owned))
            {
                return Err(AgentError::failed(format!("Docker: {err}")));
            }

            Ok(json!({ "image": format!("{name}:{tag}"), "done": "pull" }))
        }
    }
}
