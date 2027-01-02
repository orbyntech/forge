//! The flags that say on which nodes a grant or a rule holds.

use clap::Args;

use crate::api::Api;
use crate::error::Result;
use crate::support::lookup::{cluster_id, id_of, node_id, resolve};

/// Where it holds; without any of them, on every node.
#[derive(Args, Debug, Default)]
pub struct PlaceArgs {
    /// Only on this node. Without a place, it is for every node.
    #[arg(long, conflicts_with_all = ["environment", "cluster"])]
    node: Option<String>,
    /// Only on nodes of this environment (id or name).
    #[arg(long, conflicts_with = "cluster")]
    environment: Option<String>,
    /// Only on nodes of this cluster (id, name or abbreviation).
    #[arg(long)]
    cluster: Option<String>,
}

impl PlaceArgs {
    /// `<kind>:<id>` as the API takes it.
    pub(super) async fn scope(&self, api: &mut Api) -> Result<String> {
        if let Some(n) = &self.node {
            return Ok(format!("server:{}", node_id(api, n).await?));
        }

        if let Some(e) = &self.environment {
            let env = resolve(api, "/api/v1/environments", "", &["name"], "environment", e).await?;

            return Ok(format!("environment:{}", id_of(&env)));
        }

        if let Some(c) = &self.cluster {
            return Ok(format!("cluster:{}", cluster_id(api, c).await?));
        }

        Ok(format!("workspace:{}", id_of(&api.get("/api/v1/workspace").await?)))
    }
}
