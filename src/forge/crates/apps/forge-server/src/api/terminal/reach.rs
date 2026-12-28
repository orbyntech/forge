//! The remote-access area's view of other parts of the control plane
//! ([`NodeReach`]): the agent's live address, the node address the ingress
//! code picks, and a facts collection run as a job.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use forge_core::model::Server;
use forge_core::remote::NodeReach;
use forge_core::{AuthzContext, DomainError, DomainResult, Principal, ServerId};

use crate::platform::Platform;

/// [`NodeReach`] over the platform.
#[derive(Debug)]
pub struct PlatformReach(pub Arc<Platform>);

#[async_trait]
impl NodeReach for PlatformReach {
    fn live_address(&self, server: ServerId) -> Option<String> {
        forge_nodes::facts::live_address(server)
    }

    async fn node_address(&self, server: &Server) -> String {
        self.0.node_addresses().of(server).await
    }

    async fn reported_host_keys(
        &self,
        principal: Principal,
        context: AuthzContext,
        server: ServerId,
    ) -> DomainResult<Vec<String>> {
        let r = super::sites::run_as(
            &self.0,
            principal,
            context,
            server,
            forge_nodes::jobs::agent_command::NodeCommand::CollectFacts,
            Duration::from_secs(20),
        )
        .await
        .map_err(|e| DomainError::Internal(e.message))?;

        // A missing or malformed list means the agent reported no key.
        let keys = r
            .pointer("/result/ssh_host_keys")
            .and_then(serde_json::Value::as_array)
            .map(|k| k.iter().filter_map(serde_json::Value::as_str).map(str::to_owned).collect())
            .unwrap_or_default();

        Ok(keys)
    }

    async fn refresh_facts(&self, server: ServerId) -> DomainResult<()> {
        self.0.facts_collector().collect(server).await.map(|_| ()).map_err(DomainError::internal)
    }
}
