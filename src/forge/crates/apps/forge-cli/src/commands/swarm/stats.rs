//! `forge swarm stats`: live CPU and memory of a stack's tasks.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::support::lookup::enc;

use super::commands::StackRef;
use super::common::show;
use super::stacks::stack_id;

/// Live CPU and memory of a stack's running tasks.
pub(super) async fn stats(g: &Global, api: &mut Api, stack: &StackRef) -> Result<()> {
    let (id, _) = stack_id(api, stack).await?;
    let v = api.get(&format!("/api/v1/stacks/{id}/swarm")).await?;
    let cluster = v["cluster_id"].as_str().unwrap_or_default().to_owned();
    let mut nodes: Vec<String> = Vec::new();
    let mut names = BTreeMap::new();

    for s in v["status"]["services"].as_array().into_iter().flatten() {
        for t in s["tasks"].as_array().into_iter().flatten().filter(|t| t["state"] == "running") {
            let node = t["node_id"].as_str().unwrap_or_default().to_owned();
            if !node.is_empty() && !nodes.contains(&node) {
                nodes.push(node);
            }

            names.insert(t["id"].as_str().unwrap_or_default().to_owned(), s["name"].clone());
        }
    }

    if nodes.is_empty() {
        return show(g, &json!([]), None);
    }

    let path = format!("/api/v1/clusters/{}/swarm/task-stats?nodes={}", enc(&cluster), enc(&nodes.join(",")));
    let all = api.get(&path).await?;
    let rows: Vec<Value> = all
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|t| {
            let name = names.get(t["task_id"].as_str().unwrap_or_default())?;
            let mib = t["memory_bytes"].as_u64().unwrap_or(0) / (1024 * 1024);
            Some(json!({
                "service": name, "task": t["task_id"],
                "cpu": format!("{:.1}%", t["cpu_percent"].as_f64().unwrap_or(0.0)), "memory": format!("{mib} MiB"),
            }))
        })
        .collect();

    show(g, &json!(rows), Some(&[("SERVICE", "/service"), ("TASK", "/task"), ("CPU", "/cpu"), ("MEMORY", "/memory")]))
}
