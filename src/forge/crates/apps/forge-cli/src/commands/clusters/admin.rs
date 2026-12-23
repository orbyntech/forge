//! Cluster writes.

use clap::Subcommand;
use forge_api_types::cluster::UpdateCluster;
use reqwest::Method;
use serde_json::{Value, json};

use crate::error::{CliError, Result};
use crate::out::{self};
use crate::support::{DeletePrompt, confirm, confirm_delete};
use crate::{Global, connect, target};

use crate::support::input::*;
use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum ClusterAdminCmd {
    /// Create a cluster from a JSON spec (`--file spec.json`, `@-` for stdin).
    Create {
        #[arg(long)]
        file: String,
    },
    /// Update a cluster from a JSON spec, or set its region.
    Update {
        cluster: String,
        /// JSON spec of the whole cluster (`@-` for stdin), sent as `PUT`.
        #[arg(long)]
        file: Option<String>,
        /// Where the cluster runs, free text up to 64 characters (`eu-west`, `office`).
        #[arg(long, conflicts_with = "clear_region")]
        region: Option<String>,
        /// Remove the region.
        #[arg(long)]
        clear_region: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Delete a cluster.
    Delete {
        cluster: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Live state: nodes, ingress, fabric.
    Live { cluster: String },
    /// Routing table (ingress and fabric).
    Routing { cluster: String },
}

/// The `PATCH` body for `--region` / `--clear-region`, or `None` without either.
pub(crate) fn region_body(region: Option<String>, clear: bool) -> Result<Option<Value>> {
    let Some(region) = (if clear { Some(None) } else { region.map(Some) }) else { return Ok(None) };

    Ok(Some(serde_json::to_value(UpdateCluster { region: Some(region) })?))
}

pub async fn cluster_admin(g: &Global, cmd: ClusterAdminCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ClusterAdminCmd::Create { file } => {
            let body = file_body(&mut api, "POST", "/api/v1/clusters", &file).await?;
            let v = api.post("/api/v1/clusters", &body).await?;
            show(g, &v, None)
        }
        ClusterAdminCmd::Update { cluster, file, region, clear_region, yes } => {
            let region = region_body(region, clear_region)?;

            if file.is_none() && region.is_none() {
                return Err(CliError::usage("pass --file, --region or --clear-region"));
            }

            let id = cluster_id(&mut api, &cluster).await?;
            let path = format!("/api/v1/clusters/{id}");

            let body = match &file {
                Some(f) => Some(file_body(&mut api, "PUT", &path, f).await?),
                None => None,
            };

            confirm(g, yes, &format!("Update cluster {cluster}?"))?;
            let mut v = Value::Null;

            if let Some(b) = body {
                v = api.call(Method::PUT, &path, Some(&b)).await?;
            }

            if let Some(r) = region {
                v = api.call(Method::PATCH, &path, Some(&r)).await?;
            }

            show(g, &v, None)
        }
        ClusterAdminCmd::Delete { cluster, yes } => {
            let id = cluster_id(&mut api, &cluster).await?;
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Delete cluster {cluster} on {}?", t.server), expected: &cluster, yes },
            )?;
            let v = api.call(Method::DELETE, &format!("/api/v1/clusters/{id}"), None).await?;
            show(g, &v, None)
        }
        ClusterAdminCmd::Live { cluster } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let v = api.get(&format!("/api/v1/clusters/{id}/live")).await?;
            show(g, &v, None)
        }
        ClusterAdminCmd::Routing { cluster } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let v = api.get(&format!("/api/v1/clusters/{id}/routing")).await?;

            if g.output.is_machine() {
                return show(g, &v, None);
            }

            let rows: Vec<Value> = v["endpoints"].as_array().into_iter().flatten().map(routing_row).collect();
            let mut text = out::render_human(
                &Value::Array(rows),
                Some(&[
                    ("SITE", "/name"),
                    ("DOMAINS", "/domains"),
                    ("TLS", "/tls"),
                    ("SOURCE", "/source"),
                    ("EDGES", "/edges"),
                    ("UPSTREAMS", "/upstreams"),
                ]),
            );

            if v["profile"] == false {
                text.push_str(
                    "no ingress profile on this cluster: only sites with explicit edges on its nodes are listed\n",
                );
            }

            if text.lines().count() <= 1 {
                text = "no sites route through this cluster\n".to_owned();
            }

            out::emit(&text);
            Ok(())
        }
    }
}

/// One routing endpoint as a table row. `SOURCE` says `profile` (linked to
/// the cluster's ingress profile) or `edges (not linked)` for sites with
/// explicit edge nodes.
pub(crate) fn routing_row(e: &Value) -> Value {
    let names = |list: &Value, f: &dyn Fn(&Value) -> String| -> String {
        list.as_array().into_iter().flatten().map(f).collect::<Vec<_>>().join(", ")
    };
    let edges = names(&e["edges"], &|x| {
        x["name"].as_str().or_else(|| x["server_id"].as_str()).or_else(|| x.as_str()).unwrap_or("?").to_owned()
    });
    let ups = names(&e["targets"], &|t| {
        names(&t["upstreams"], &|u| {
            let who = u["node"].as_str().map(|n| format!(" ({n})")).unwrap_or_default();
            format!("{}{who}", u["address"].as_str().unwrap_or("?"))
        })
    });

    let source = match (e["source"].as_str(), e["linked"].as_bool()) {
        (Some("edges"), _) | (_, Some(false)) => "edges (not linked)".to_owned(),
        (Some(s), _) => s.to_owned(),
        (None, _) => "profile".to_owned(),
    };

    json!({
        "name": e["name"],
        "domains": e["domains"],
        "tls": e["tls"],
        "source": source,
        "edges": edges,
        "upstreams": ups,
    })
}
