//! The [`Sites`] service and its reads and writes.

use std::sync::Arc;

use forge_catalog::ingress::Target;
use forge_core::clock::Clock;
use forge_core::model::{Cluster, Site};
use forge_core::node_jobs::{EndpointFlow, NodeJob, NodeJobs};
use forge_core::ports::{AuditRecorder, ClusterRepository, ServerRepository, ServiceRepository, SiteRepository};
use forge_core::{ClusterId, DomainError, DomainResult, ServerId, ServiceId, WorkspaceId};
use serde_json::Value;

use crate::endpoints::EndpointService;
use crate::profiles::{Actor, Profiles};
use crate::routing::Routing;
use crate::{IngressError, IngressResult};

/// The site use cases.
#[derive(Debug, Clone)]
pub struct Sites {
    pub sites: Arc<dyn SiteRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub routing: Arc<Routing>,
    pub profiles: Arc<Profiles>,
    pub endpoints: Arc<EndpointService>,
    pub node_jobs: Arc<dyn NodeJobs>,
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
}

impl Sites {
    /// Every site.
    pub async fn list(&self) -> DomainResult<Vec<Site>> {
        self.sites.list_sites().await
    }

    /// The sites of workspace `ws`, by name.
    pub async fn list_workspace(&self, ws: WorkspaceId) -> DomainResult<Vec<Site>> {
        self.sites.list_workspace_sites(ws).await
    }

    /// Site `id` of workspace `ws`; sites of other workspaces are not found.
    pub async fn load(&self, ws: WorkspaceId, id: &str) -> DomainResult<Site> {
        self.sites
            .get_site(id)
            .await?
            .filter(|s| s.workspace_id == ws)
            .ok_or_else(|| DomainError::NotFound("site not found".into()))
    }

    /// Writes `site` as it is.
    pub async fn put(&self, site: &Site) -> DomainResult<()> {
        self.sites.put_site(site).await
    }

    /// Deletes site `id`.
    pub async fn delete(&self, id: &str) -> DomainResult<()> {
        self.sites.delete_site(id).await
    }

    /// Writes `site` and claims its domains in one transaction (D-203). A
    /// domain another site serves leaves nothing written and returns that
    /// site's name (its id when it is gone) and the domain.
    pub async fn save_claiming(&self, site: &Site) -> DomainResult<Option<(String, String)>> {
        let Err(taken) = self.sites.save_site_claiming(site).await? else { return Ok(None) };
        let owner = self.sites.get_site(&taken.site_id).await?.map_or(taken.site_id.clone(), |s| s.name);

        Ok(Some((owner, taken.domain)))
    }

    /// Node `id`.
    pub async fn server(&self, id: ServerId) -> DomainResult<forge_core::model::Server> {
        self.servers.get_server(id).await
    }

    /// Cluster `id` of workspace `ws`: a 400 `cluster not found` otherwise.
    pub async fn workspace_cluster(&self, id: ClusterId, ws: WorkspaceId) -> IngressResult<Cluster> {
        let cluster =
            self.clusters.get_cluster(id).await.map_err(|_| IngressError::bad_request("cluster not found"))?;

        if cluster.workspace_id != ws {
            return Err(IngressError::bad_request("cluster not found"));
        }

        Ok(cluster)
    }

    /// Typed targets must belong to workspace `ws`: a node, a service or a
    /// cluster of another workspace is not found (a 400).
    pub async fn check_targets_ws(&self, ws: WorkspaceId, targets: &[&Target]) -> IngressResult<()> {
        for t in targets.iter().copied() {
            match t {
                Target::Node { server_id, .. } => {
                    let id: ServerId = server_id.parse().map_err(|_| IngressError::bad_request("invalid node id"))?;
                    let found = match self.servers.get_server(id).await {
                        Ok(s) => s.workspace_id == ws,
                        Err(DomainError::NotFound(_)) => false,
                        Err(e) => return Err(e.into()),
                    };

                    if !found {
                        return Err(IngressError::bad_request(format!("node {server_id} not found")));
                    }
                }
                Target::App { service_id, .. } => {
                    let id: ServiceId =
                        service_id.parse().map_err(|_| IngressError::bad_request("invalid service id"))?;
                    let found = self.services.get_service(id).await?.is_some_and(|a| a.workspace_id == ws);
                    if !found {
                        return Err(IngressError::bad_request(format!("service {service_id} not found")));
                    }
                }
                Target::Swarm { cluster_id, .. } => {
                    let id: ClusterId =
                        cluster_id.parse().map_err(|_| IngressError::bad_request("invalid cluster id"))?;

                    let found = match self.clusters.get_cluster(id).await {
                        Ok(c) => c.workspace_id == ws,
                        Err(DomainError::NotFound(_)) => false,
                        Err(e) => return Err(e.into()),
                    };

                    if !found {
                        return Err(IngressError::bad_request(format!("cluster {cluster_id} not found")));
                    }
                }
                Target::External { .. } => {}
            }
        }

        Ok(())
    }

    /// Runs one node command as `actor` and waits up to `wait` for it,
    /// optionally marked as sent by the endpoint flow. The job runner
    /// re-authorizes the principal before every step.
    pub async fn run_node(
        &self,
        actor: &Actor,
        server: ServerId,
        command: Value,
        wait: std::time::Duration,
        endpoint: Option<EndpointFlow>,
    ) -> IngressResult<Value> {
        let job =
            NodeJob { principal: actor.principal.clone(), context: actor.context, server, command, wait, endpoint };
        let outcome = self.node_jobs.run(job).await?;

        Ok(outcome.to_value())
    }
}
