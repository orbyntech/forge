//! `forge swarm volumes`: the volumes of every swarm member.

use serde_json::json;

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::support::lookup::{cluster_id, enc};

use super::common::show;

/// Volumes of every swarm member, with the node they are on.
pub(super) async fn volumes(g: &Global, api: &mut Api, cluster: &str) -> Result<()> {
    let id = cluster_id(api, cluster).await?;
    let view = api.get(&format!("/api/v1/clusters/{}/swarm", enc(&id))).await?;
    let mut rows = Vec::new();

    for m in view["members"].as_array().into_iter().flatten() {
        let server = m["server_id"].as_str().unwrap_or_default().to_owned();
        let host = m["hostname"].clone();

        match api.get(&format!("/api/v1/servers/{}/docker/volumes", enc(&server))).await {
            Ok(v) => {
                let list = v["volumes"].as_array().or_else(|| v.as_array()).cloned().unwrap_or_default();

                for vol in list {
                    rows.push(json!({
                        "node": host, "name": vol["name"], "driver": vol["driver"],
                        "used_by": vol["used_by"], "size": vol["size"],
                    }));
                }
            }
            Err(e) => rows.push(json!({ "node": host, "name": format!("(error: {e})") })),
        }
    }

    show(
        g,
        &json!(rows),
        Some(&[("NODE", "/node"), ("VOLUME", "/name"), ("DRIVER", "/driver"), ("USED BY", "/used_by")]),
    )
}
