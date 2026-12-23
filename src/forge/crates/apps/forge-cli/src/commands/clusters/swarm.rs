//! `forge clusters swarm`: a cluster's Docker Swarm membership.

use std::collections::BTreeMap;
use std::time::Duration;

use clap::{Subcommand, ValueEnum};
use forge_api_types::swarm::JoinInput;
use forge_core::swarm::MemberRole;
use reqwest::Method;
use serde::Serialize;
use serde_json::{Value, json};

use crate::Global;
use crate::error::{CliError, Result};
use crate::support::lookup::{cluster_id, enc, node_id};
use crate::support::resolve::response_id;
use crate::support::{DeletePrompt, confirm, confirm_delete, wait_jobs};
use crate::{connect, target};

use crate::support::container::{WaitFlags, job_or_wait, pairs, show};

#[derive(ValueEnum, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Manager,
    Worker,
}

#[derive(ValueEnum, Serialize, Debug, Clone, Copy)]
#[serde(rename_all = "snake_case")]
pub enum Availability {
    /// Takes new tasks.
    Active,
    /// Keeps its tasks, takes no new ones.
    Pause,
    /// Moves its tasks to other nodes.
    Drain,
}

#[derive(Subcommand, Debug)]
pub enum ClusterSwarmCmd {
    /// Members, live Swarm nodes and manager quorum of a Swarm cluster.
    Status { cluster: String },
    /// Add a node to the cluster's swarm; the first node creates it.
    Join {
        cluster: String,
        /// Node id, host name or name.
        node: String,
        /// The first node is always a manager. Keep 1, 3 or 5 managers.
        #[arg(long, value_enum, default_value = "worker")]
        role: Role,
        /// Address or interface other nodes reach this one on.
        #[arg(long)]
        advertise_addr: Option<String>,
        /// Overlay address pool (CIDR), first node only; repeat for more.
        #[arg(long = "addr-pool", value_name = "CIDR")]
        addr_pools: Vec<String>,
        /// Lock manager keys at rest, first node only.
        #[arg(long)]
        autolock: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Remove a node from the swarm.
    Leave {
        cluster: String,
        node: String,
        /// Leave even when the node is unreachable or the last manager.
        #[arg(long)]
        force: bool,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
        #[command(flatten)]
        wait: WaitFlags,
    },
    /// Change a member's role, availability or labels.
    Node {
        cluster: String,
        node: String,
        #[arg(long, value_enum)]
        role: Option<Role>,
        #[arg(long, value_enum)]
        availability: Option<Availability>,
        /// Replace the node's labels with these (`KEY=VALUE`, repeat).
        #[arg(long = "label", value_name = "KEY=VALUE")]
        labels: Vec<String>,
        /// Remove every label.
        #[arg(long, conflicts_with = "labels")]
        clear_labels: bool,
    },
    /// Rotate the swarm's join tokens.
    RotateTokens {
        cluster: String,
        #[arg(long)]
        worker: bool,
        #[arg(long)]
        manager: bool,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn cluster_swarm(g: &Global, cmd: ClusterSwarmCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let base = |id: &str| format!("/api/v1/clusters/{}/swarm", enc(id));

    match cmd {
        ClusterSwarmCmd::Status { cluster } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let v = api.get(&base(&id)).await?;
            show(g, &v, None)
        }
        ClusterSwarmCmd::Join { cluster, node, role, advertise_addr, addr_pools, autolock, wait } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let server = node_id(&mut api, &node).await?;
            let body = join_body(server, role, advertise_addr, addr_pools, autolock)?;
            let v = api.post(&format!("{}/members", base(&id)), &body).await?;

            // The join job, plus Docker installs it waits for.
            let mut jobs = vec![v["job"]["id"].as_str().unwrap_or_default().to_owned()];
            jobs.retain(|j| !j.is_empty());

            if wait.wait && !jobs.is_empty() {
                let done = wait_jobs(&mut api, &jobs, Duration::from_secs(wait.timeout)).await?;
                return show(g, &json!(done), None);
            }

            show(g, &v, None)
        }
        ClusterSwarmCmd::Leave { cluster, node, force, yes, wait } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let server = node_id(&mut api, &node).await?;
            confirm_delete(
                g,
                &DeletePrompt { what: &format!("Remove {node} from the swarm of {cluster}?"), expected: &node, yes },
            )?;
            let path = format!("{}/members/{}?force={force}", base(&id), enc(&server));
            let v = api.call(Method::DELETE, &path, None).await?;
            job_or_wait(g, &mut api, v, wait).await
        }
        ClusterSwarmCmd::Node { cluster, node, role, availability, labels, clear_labels } => {
            let id = cluster_id(&mut api, &cluster).await?;
            let server = node_id(&mut api, &node).await?;

            let labels = if clear_labels {
                Some(BTreeMap::new())
            } else if labels.is_empty() {
                None
            } else {
                Some(pairs(&labels, "--label")?)
            };

            if role.is_none() && availability.is_none() && labels.is_none() {
                return Err(CliError::usage(
                    "nothing to change: give --role, --availability, --label or --clear-labels",
                ));
            }

            let body = json!({ "role": role, "availability": availability, "labels": labels });
            let v = api.call(Method::PATCH, &format!("{}/members/{}", base(&id), enc(&server)), Some(&body)).await?;
            show(g, &v, None)
        }
        ClusterSwarmCmd::RotateTokens { cluster, worker, manager, yes } => {
            if !worker && !manager {
                return Err(CliError::usage("give --worker, --manager or both"));
            }

            let id = cluster_id(&mut api, &cluster).await?;
            confirm(g, yes, &format!("Rotate the join tokens of {cluster}? Old tokens stop working."))?;
            let v = api
                .post(&format!("{}/tokens/rotate", base(&id)), &json!({"worker": worker, "manager": manager}))
                .await?;
            show(g, &v, None)
        }
    }
}

/// The body of `POST /api/v1/clusters/{id}/swarm/members`.
pub(super) fn join_body(
    server_id: String,
    role: Role,
    advertise_addr: Option<String>,
    default_addr_pool: Vec<String>,
    autolock: bool,
) -> Result<Value> {
    let server_id = response_id(&server_id)?;

    let role = match role {
        Role::Manager => MemberRole::Manager,
        Role::Worker => MemberRole::Worker,
    };

    Ok(serde_json::to_value(JoinInput { server_id, role, advertise_addr, default_addr_pool, autolock })?)
}
