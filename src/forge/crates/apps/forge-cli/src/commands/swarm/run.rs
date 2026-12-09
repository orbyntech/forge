//! Dispatches `forge swarm` and runs the node, network and health subcommands.

use std::collections::BTreeMap;

use reqwest::Method;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::commands::clusters::{ClusterSwarmCmd, Role};
use crate::error::{CliError, Result};
use crate::out::Col;
use crate::support::confirm;
use crate::support::lookup::{cluster_id, enc, node_id};
use crate::{connect, target};

use super::commands::{Mode, NetworkCmd, SwarmCmd};
use super::common::show;
use super::objects::objects;
use super::stacks::stacks;
use super::stats::stats;
use super::volumes::volumes;

const NODE_COLS: &[Col] = &[
    ("HOSTNAME", "/hostname"),
    ("ROLE", "/role"),
    ("AVAILABILITY", "/availability"),
    ("STATE", "/state"),
    ("MANAGER", "/manager_status"),
    ("LEADER", "/leader"),
    ("ADDRESS", "/addr"),
    ("ENGINE", "/engine_version"),
];

const NETWORK_COLS: &[Col] = &[
    ("NAME", "/name"),
    ("DRIVER", "/driver"),
    ("SUBNETS", "/subnets"),
    ("ENCRYPTED", "/encrypted"),
    ("ATTACHABLE", "/attachable"),
    ("INGRESS", "/ingress"),
    ("SERVICES", "/services"),
];

pub async fn run(g: &Global, cmd: SwarmCmd) -> Result<()> {
    // Membership commands are the `forge clusters swarm` ones.
    let member = match cmd {
        SwarmCmd::Status { cluster } => Some(ClusterSwarmCmd::Status { cluster }),
        SwarmCmd::Init { cluster, node, advertise_addr, addr_pools, autolock, wait } => Some(ClusterSwarmCmd::Join {
            cluster,
            node,
            role: Role::Manager,
            advertise_addr,
            addr_pools,
            autolock,
            wait,
        }),
        SwarmCmd::Join { cluster, node, role, advertise_addr, wait } => Some(ClusterSwarmCmd::Join {
            cluster,
            node,
            role,
            advertise_addr,
            addr_pools: Vec::new(),
            autolock: false,
            wait,
        }),
        SwarmCmd::Leave { cluster, node, force, yes, wait } => {
            Some(ClusterSwarmCmd::Leave { cluster, node, force, yes, wait })
        }
        SwarmCmd::Tokens { cluster, worker, manager, yes } => {
            Some(ClusterSwarmCmd::RotateTokens { cluster, worker, manager, yes })
        }
        SwarmCmd::Services(s) => return crate::commands::services::service_swarm(g, s).await,
        other => return run_rest(g, other).await,
    };

    match member {
        Some(m) => crate::commands::clusters::cluster_swarm(g, m).await,
        None => Ok(()),
    }
}

async fn node_change(api: &mut Api, cluster: &str, node: &str, body: Value) -> Result<Value> {
    let id = cluster_id(api, cluster).await?;
    let server = node_id(api, node).await?;

    api.call(Method::PATCH, &format!("/api/v1/clusters/{}/swarm/members/{}", enc(&id), enc(&server)), Some(&body)).await
}

async fn run_rest(g: &Global, cmd: SwarmCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let api = &mut api;

    match cmd {
        SwarmCmd::Nodes { cluster } => {
            let id = cluster_id(api, &cluster).await?;
            let v = api.get(&format!("/api/v1/clusters/{}/swarm", enc(&id))).await?;
            if let Some(e) = v["nodes_error"].as_str() {
                return Err(CliError::new(crate::error::Exit::General, e.to_owned()));
            }

            show(g, &v["nodes"], Some(NODE_COLS))
        }
        SwarmCmd::Promote { cluster, node } => {
            show(g, &node_change(api, &cluster, &node, json!({"role": "manager"})).await?, Some(NODE_COLS))
        }
        SwarmCmd::Demote { cluster, node } => {
            show(g, &node_change(api, &cluster, &node, json!({"role": "worker"})).await?, Some(NODE_COLS))
        }
        SwarmCmd::Drain { cluster, node } => {
            show(g, &node_change(api, &cluster, &node, json!({"availability": "drain"})).await?, Some(NODE_COLS))
        }
        SwarmCmd::Activate { cluster, node } => {
            show(g, &node_change(api, &cluster, &node, json!({"availability": "active"})).await?, Some(NODE_COLS))
        }
        SwarmCmd::Pause { cluster, node } => {
            show(g, &node_change(api, &cluster, &node, json!({"availability": "pause"})).await?, Some(NODE_COLS))
        }
        SwarmCmd::Labels { cluster, node, labels, clear } => {
            if labels.is_empty() && !clear {
                return Err(CliError::usage("give --label KEY=VALUE (repeat) or --clear"));
            }

            let map = pairs(&labels)?;
            show(g, &node_change(api, &cluster, &node, json!({"labels": map})).await?, Some(NODE_COLS))
        }
        SwarmCmd::Addresses { cluster, node } => {
            let id = cluster_id(api, &cluster).await?;
            let server = node_id(api, &node).await?;
            let v =
                api.get(&format!("/api/v1/clusters/{}/swarm/addresses?server_id={}", enc(&id), enc(&server))).await?;
            show(g, &v, Some(&[("ADDRESS", "/address"), ("SOURCE", "/source"), ("INTERFACE", "/interface")]))
        }
        SwarmCmd::Convert { cluster, to, check, yes } => {
            let id = cluster_id(api, &cluster).await?;
            let to_s = serde_json::to_value(to).map_err(|e| CliError::usage(e.to_string()))?;
            let path = format!("/api/v1/clusters/{}/convert", enc(&id));
            let cols: &[Col] = &[("CHECK", "/name"), ("OK", "/ok"), ("DETAIL", "/detail")];

            if check {
                let v = api.get(&format!("{path}?to={}", to_s.as_str().unwrap_or_default())).await?;
                return show(g, &v["checks"], Some(cols));
            }

            confirm(g, yes, &format!("Switch cluster {cluster} to {} mode?", to_s.as_str().unwrap_or_default()))?;
            let v = api.post(&path, &convert_body(to)?).await?;
            show(g, &v["checks"], Some(cols))
        }
        SwarmCmd::Stacks(s) => stacks(g, api, s).await,
        SwarmCmd::Secrets(o) => objects(g, api, "secret", o).await,
        SwarmCmd::Configs(o) => objects(g, api, "config", o).await,
        SwarmCmd::Networks(NetworkCmd::Ls { cluster }) => {
            let id = cluster_id(api, &cluster).await?;
            show(g, &api.get(&format!("/api/v1/clusters/{}/swarm/networks", enc(&id))).await?, Some(NETWORK_COLS))
        }
        SwarmCmd::Networks(NetworkCmd::Shared { cluster }) => {
            let id = cluster_id(api, &cluster).await?;
            api.post(&format!("/api/v1/clusters/{}/swarm/networks/shared", enc(&id)), &json!({})).await?;
            show(g, &json!({ "network": "forge-shared", "ready": true }), None)
        }
        SwarmCmd::Volumes { cluster } => volumes(g, api, &cluster).await,
        SwarmCmd::Stats { stack } => stats(g, api, &stack).await,
        _ => Ok(()),
    }
}

/// The body of `POST /api/v1/clusters/{id}/convert`.
pub(super) fn convert_body(to: Mode) -> Result<Value> {
    Ok(json!({ "to": to }))
}

fn pairs(items: &[String]) -> Result<BTreeMap<String, String>> {
    items
        .iter()
        .map(|s| {
            s.split_once('=')
                .filter(|(k, _)| !k.trim().is_empty())
                .map(|(k, v)| (k.trim().to_owned(), v.to_owned()))
                .ok_or_else(|| CliError::usage(format!("--label: `{s}` is not KEY=VALUE")))
        })
        .collect()
}
