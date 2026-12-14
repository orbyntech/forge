//! `forge clusters`: list and manage clusters.

use clap::Subcommand;

use crate::error::Result;
use crate::out::{self, Col};
use crate::{Global, connect, target};

use crate::support::*;

#[derive(Subcommand, Debug)]
pub enum ClustersCmd {
    /// List clusters.
    List {
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Show one cluster (id or name).
    Get { cluster: String },
    #[command(flatten)]
    Admin(crate::commands::clusters::ClusterAdminCmd),
    /// The cluster's ingress profile: get, set, apply, remove.
    #[command(subcommand)]
    Ingress(crate::commands::clusters::ingress::IngressCmd),
    /// Docker Swarm of a Swarm-mode cluster: members, roles, tokens.
    #[command(subcommand)]
    Swarm(crate::commands::clusters::ClusterSwarmCmd),
    /// The cluster network (WireGuard mesh and container networks): get,
    /// suggest, set, apply, resync, remove.
    #[command(subcommand)]
    Network(crate::commands::clusters::network::NetworkCmd),
}

pub async fn clusters(g: &Global, cmd: ClustersCmd) -> Result<()> {
    let cmd = match cmd {
        ClustersCmd::Admin(a) => return crate::commands::clusters::cluster_admin(g, a).await,
        ClustersCmd::Ingress(i) => return crate::commands::clusters::ingress::run(g, i).await,
        ClustersCmd::Swarm(s) => return crate::commands::clusters::cluster_swarm(g, s).await,
        ClustersCmd::Network(n) => return crate::commands::clusters::network::run(g, n).await,
        other => other,
    };

    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ClustersCmd::List { paging } => {
            let v = api.get("/api/v1/clusters").await?;
            let cols: &[Col] = &[
                ("ID", "/id"),
                ("NAME", "/name"),
                ("ABBR", "/abbr"),
                ("REGION", "/region"),
                ("NODES", "/node_count"),
                ("ENVIRONMENTS", "/environment_count"),
                ("SERVICES", "/service_count"),
                ("DESCRIPTION", "/description"),
            ];
            out::list_value(g.output, v, "", Some(cols), paging);
            Ok(())
        }
        ClustersCmd::Get { cluster } => {
            // Id, name or abbreviation (case-insensitive), like the other cluster commands.
            let id = crate::support::lookup::cluster_id(&mut api, &cluster).await?;
            let v = api.get(&format!("/api/v1/clusters/{id}")).await?;
            show(g, &v, None)
        }
        ClustersCmd::Admin(_) | ClustersCmd::Ingress(_) | ClustersCmd::Swarm(_) | ClustersCmd::Network(_) => Ok(()),
    }
}
