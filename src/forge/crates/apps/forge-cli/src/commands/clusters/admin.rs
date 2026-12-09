//! Cluster writes.

use clap::Subcommand;
use reqwest::Method;
use serde_json::{Value, json};

use crate::error::Result;
use crate::out::{self};
use crate::support::confirm;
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
    /// Update a cluster from a JSON spec.
    Update {
        cluster: String,
        #[arg(long)]
        file: String,
        #[arg(long)]
        yes: bool,
    },
    /// Delete a cluster.
    Delete {
        cluster: String,
        #[arg(long)]
        yes: bool,
    },
    /// Live state: nodes, ingress, fabric.
    Live { cluster: String },
    /// Routing table (ingress and fabric).
    Routing { cluster: String },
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
        ClusterAdminCmd::Update { cluster, file, yes } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let body = file_body(&mut api, "PUT", &format!("/api/v1/clusters/{id}"), &file).await?;
            confirm(g, yes, &format!("Update cluster {cluster}?"))?;
            let v = api.call(Method::PUT, &format!("/api/v1/clusters/{id}"), Some(&body)).await?;
            show(g, &v, None)
        }
        ClusterAdminCmd::Delete { cluster, yes } => {
            let id = cluster_id(&mut api, &cluster).await?;
            confirm(g, yes, &format!("Delete cluster {cluster} on {}?", t.server))?;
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
