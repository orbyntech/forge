//! `forge docker ps`: the containers of many nodes at once, read by the
//! server from each node (`GET /api/v1/docker/containers`).

use serde::Serialize;
use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Col, Format};
use crate::support::lookup::{cluster_id, enc, node_id};

const COLS: &[Col] = &[
    ("NODE", "/node"),
    ("ID", "/id"),
    ("NAME", "/name"),
    ("IMAGE", "/image"),
    ("STATE", "/state"),
    ("STATUS", "/status"),
];

/// The query string for `--cluster` and `--node` (already ids).
pub(crate) fn ps_path(cluster: Option<&str>, node: Option<&str>) -> String {
    let mut q = Vec::new();

    if let Some(c) = cluster {
        q.push(format!("cluster={}", enc(c)));
    }

    if let Some(n) = node {
        q.push(format!("node={}", enc(n)));
    }

    if q.is_empty() {
        "/api/v1/docker/containers".to_owned()
    } else {
        format!("/api/v1/docker/containers?{}", q.join("&"))
    }
}

/// A table row of `forge docker ps`.
#[derive(Serialize)]
struct PsRow<'a> {
    node: &'a str,
    /// The first 12 characters, as `docker ps` shows it.
    id: String,
    name: &'a Value,
    image: &'a Value,
    state: &'a Value,
    status: &'a Value,
}

/// One table row per container, and `node: error` lines for the nodes that
/// did not answer.
pub(crate) fn ps_rows(v: &Value) -> Result<(Vec<Value>, Vec<String>)> {
    let mut rows = Vec::new();
    let mut failed = Vec::new();

    for n in v["nodes"].as_array().into_iter().flatten() {
        let name = n["node_name"].as_str().or(n["node_id"].as_str()).unwrap_or("?");

        if n["ok"] != true {
            failed.push(format!("{name}: {}", n["error"].as_str().unwrap_or("no answer")));

            continue;
        }

        for c in n["containers"].as_array().into_iter().flatten() {
            // A container without an id gets an empty cell
            let id: String = c["id"].as_str().into_iter().flat_map(str::chars).take(12).collect();
            let row = PsRow {
                node: name,
                id,
                name: &c["name"],
                image: &c["image"],
                state: &c["state"],
                status: &c["status"],
            };
            rows.push(serde_json::to_value(row)?);
        }
    }

    Ok((rows, failed))
}

/// `forge docker ps [--cluster] [--node]`.
pub async fn ps(g: &Global, api: &mut Api, cluster: Option<&str>, node: Option<&str>) -> Result<()> {
    let cluster = match cluster {
        Some(c) => Some(cluster_id(api, c).await?),
        None => None,
    };

    let node = match node {
        Some(n) => Some(node_id(api, n).await?),
        None => None,
    };

    let v = api.get(&ps_path(cluster.as_deref(), node.as_deref())).await?;

    if g.output != Format::Table {
        out::result(g.output, &v, None);

        return Ok(());
    }

    let (rows, failed) = ps_rows(&v)?;
    out::result(g.output, &Value::Array(rows), Some(COLS));

    for f in failed {
        crate::errln!("not read: {f}");
    }

    Ok(())
}
