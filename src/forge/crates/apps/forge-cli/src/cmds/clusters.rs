//! `forge clusters`: list and manage clusters.

use clap::Subcommand;

use crate::error::Result;
use crate::out::{self, Col};
use crate::{Global, connect, target};

use super::*;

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
    Admin(crate::admincmd::ClusterAdminCmd),
    /// The cluster's ingress profile: get, set, apply, remove.
    #[command(subcommand)]
    Ingress(crate::ingresscmd::IngressCmd),
    /// Docker Swarm of a Swarm-mode cluster: members, roles, tokens.
    #[command(subcommand)]
    Swarm(crate::containercmd::ClusterSwarmCmd),
    /// The cluster network (WireGuard mesh and container networks): get,
    /// suggest, set, apply, resync, remove.
    #[command(subcommand)]
    Network(crate::networkcmd::NetworkCmd),
}

pub async fn clusters(g: &Global, cmd: ClustersCmd) -> Result<()> {
    let cmd = match cmd {
        ClustersCmd::Admin(a) => return crate::admincmd::cluster_admin(g, a).await,
        ClustersCmd::Ingress(i) => return crate::ingresscmd::run(g, i).await,
        ClustersCmd::Swarm(s) => return crate::containercmd::cluster_swarm(g, s).await,
        ClustersCmd::Network(n) => return crate::networkcmd::run(g, n).await,
        other => other,
    };

    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        ClustersCmd::List { paging } => {
            let v = api.get("/api/v1/clusters").await?;
            let cols: &[Col] = &[("ID", "/id"), ("NAME", "/name"), ("ABBR", "/abbr"), ("DESCRIPTION", "/description")];
            out::list_value(g.output, v, "", Some(cols), paging);
            Ok(())
        }
        ClustersCmd::Get { cluster } => {
            // Id, name or abbreviation (case-insensitive), like the other cluster commands.
            let id = crate::admincmd::cluster_id(&mut api, &cluster).await?;
            let v = api.get(&format!("/api/v1/clusters/{id}")).await?;
            show(g, &v, None)
        }
        ClustersCmd::Admin(_) | ClustersCmd::Ingress(_) | ClustersCmd::Swarm(_) | ClustersCmd::Network(_) => Ok(()),
    }
}
