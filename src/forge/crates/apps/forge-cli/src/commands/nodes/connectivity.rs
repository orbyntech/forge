//! `forge nodes connectivity` without a node: the latest probe result of
//! every node you can see, or of one cluster, as one list of links
//! (`GET /api/v1/connectivity`).

use std::collections::HashMap;

use serde::Serialize;
use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Col, Format};
use crate::support::lookup::{cluster_id, enc, id_of};

const COLS: &[Col] =
    &[("FROM", "/from"), ("TO", "/to"), ("OK", "/ok"), ("LATENCY MS", "/latency_ms"), ("CHECKED", "/checked_at")];

/// A table row of the fleet's links.
#[derive(Serialize)]
struct LinkRow<'a> {
    from: String,
    to: String,
    ok: &'a Value,
    latency_ms: &'a Value,
    checked_at: &'a Value,
}

/// The links as table rows, with node ids replaced by the names in `names`.
pub(crate) fn link_rows(v: &Value, names: &HashMap<String, String>) -> Result<Vec<Value>> {
    let name = |id: &Value| {
        let id = id.as_str().unwrap_or("?");

        names.get(id).cloned().unwrap_or_else(|| id.to_owned())
    };

    v["links"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|l| {
            let row = LinkRow {
                from: name(&l["from"]),
                to: name(&l["to"]),
                ok: &l["ok"],
                latency_ms: &l["latency_ms"],
                checked_at: &l["checked_at"],
            };

            Ok(serde_json::to_value(row)?)
        })
        .collect()
}

/// Prints the fleet's links, newest probe per node.
pub async fn fleet(g: &Global, api: &mut Api, cluster: Option<&str>) -> Result<()> {
    let path = match cluster {
        Some(c) => format!("/api/v1/connectivity?cluster={}", enc(&cluster_id(api, c).await?)),
        None => "/api/v1/connectivity".to_owned(),
    };

    let v = api.get(&path).await?;

    if g.output != Format::Table {
        out::result(g.output, &v, None);

        return Ok(());
    }

    let names: HashMap<String, String> = api
        .get("/api/v1/servers")
        .await?
        .as_array()
        .into_iter()
        .flatten()
        .map(|s| (id_of(s), s["display_name"].as_str().or(s["hostname"].as_str()).unwrap_or("?").to_owned()))
        .collect();
    let rows = link_rows(&v, &names)?;

    if rows.is_empty() {
        crate::outln!("No probe results yet: run `forge nodes connectivity <node> --probe` on a node.");

        return Ok(());
    }

    out::result(g.output, &Value::Array(rows), Some(COLS));

    Ok(())
}
