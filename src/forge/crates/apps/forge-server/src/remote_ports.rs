//! The remote-access area's adapters over other parts of the control plane:
//! the service-port [catalogue](crate::service_ports) and the node
//! [labels](forge_nodes::names) that tunnel targets are chosen by.

use std::sync::Arc;

use async_trait::async_trait;
use forge_core::model::Server;
use forge_core::stacks::StackPlans;
use forge_core::tunnels::{NodeLabels, NodeNames, ServiceCatalogue, ServicePort};
use forge_core::{DomainError, DomainResult, WorkspaceId};

use crate::platform::Platform;

/// [`ServiceCatalogue`] over the platform; `plans` plans stacks.
#[derive(Debug)]
pub struct PlatformCatalogue {
    pub platform: Arc<Platform>,
    pub plans: Arc<dyn StackPlans>,
}

#[async_trait]
impl ServiceCatalogue for PlatformCatalogue {
    async fn catalogue(&self, ws: WorkspaceId) -> DomainResult<Vec<ServicePort>> {
        crate::service_ports::catalogue(&self.platform, self.plans.as_ref(), ws).await.map_err(DomainError::internal)
    }
}

/// [`NodeNames`] over the stored labels.
#[derive(Debug)]
pub struct StoredNodeNames(pub Arc<Platform>);

#[async_trait]
impl NodeNames for StoredNodeNames {
    async fn labels(&self, ws: Option<WorkspaceId>, servers: &[Server]) -> DomainResult<NodeLabels> {
        let stored = match ws {
            Some(ws) => forge_nodes::names::stored_labels(&self.0.store, ws).await.map_err(DomainError::internal)?,
            None => Default::default(),
        };

        let refs: Vec<&Server> = servers.iter().collect();

        Ok(forge_nodes::names::node_labels(&refs, &stored).into_iter().map(|(id, l)| (id, l.label)).collect())
    }

    async fn label(&self, ws: WorkspaceId, server: &Server) -> DomainResult<String> {
        let labels = forge_nodes::names::stored_labels(&self.0.store, ws).await.map_err(DomainError::internal)?;

        Ok(labels.get(&server.id).map_or_else(|| forge_nodes::names::derived_label(server), |(l, _)| l.clone()))
    }
}
