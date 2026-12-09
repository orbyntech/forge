//! The handles every product area shares (refactor step S4). `Services`
//! holds one `Platform` and dereferences to it, and each area's state holds
//! the same `Arc`, so shared helpers take `&Platform` instead of the whole
//! server state.

use std::sync::Arc;

use forge_core::Clock;
use forge_core::allowed_hosts::AllowedHosts;
use forge_core::public_address::PublicAddress;
use forge_jobs::JobEngine;
use forge_proto::CommandSigner;
use forge_store::Store;

use crate::agent_hub::CommandQueue;
use crate::config::ServerConfig;

/// Infrastructure every area's state may reach: configuration, the store,
/// the clock, the job engine, the agent hub and command signer that send
/// commands to nodes, and the console address checks.
///
/// - **What it is for:** shared helpers (the node command runner, facts,
///   the origin and signed-in checks) take `&Platform`, so an area's state
///   can call them without the whole server state.
/// - **The store leaves at S12.** Each area loses store access as it is
///   extracted (S5 to S12); when S12 is done nothing reaches the store
///   through here.
/// - **Feature services do not belong here.** A service belongs to its
///   area's state. These eight fields are the whole set: add none without
///   the maintainer's agreement.
#[derive(Debug)]
pub struct Platform {
    pub config: ServerConfig,
    /// Leaves at S12, when the last area is extracted.
    pub store: Store,
    pub clock: Arc<dyn Clock>,
    pub jobs: Arc<JobEngine>,
    pub hub: Arc<CommandQueue>,
    pub signer: Arc<CommandSigner>,
    /// The console address used in links people follow: the runtime setting
    /// `server.public_address`, else `public_url` (D-120).
    pub public_address: PublicAddress,
    /// Hosts the console answers on (`server.allowed_hosts`, D-167).
    pub allowed_hosts: AllowedHosts,
}

impl Platform {
    /// Collects node facts through this control plane's agent link.
    #[must_use]
    pub fn facts_collector(&self) -> forge_nodes::facts::FactsCollector {
        forge_nodes::facts::FactsCollector {
            hub: self.hub.clone(),
            signer: self.signer.clone(),
            facts: std::sync::Arc::new(self.store.clone()),
            clock: self.clock.clone(),
        }
    }

    /// The node-job runner over the platform's store, job engine and agent
    /// hub.
    #[must_use]
    pub fn node_job_runner(&self) -> crate::api::NodeJobRunner {
        crate::api::NodeJobRunner::new(
            Arc::new(self.store.clone()),
            Arc::new(self.store.clone()),
            self.jobs.clone(),
            self.hub.clone(),
            crate::agent_hub::link_window(self.config.heartbeat_hold_secs),
        )
    }

    /// Picks the address a node is reached at.
    #[must_use]
    pub fn node_addresses(&self) -> forge_ingress::node_addresses::NodeAddresses {
        forge_ingress::node_addresses::NodeAddresses {
            endpoints: std::sync::Arc::new(self.store.clone()),
            facts: std::sync::Arc::new(self.store.clone()),
            live_address: forge_nodes::facts::live_address,
        }
    }

    /// Resolves a resource's ancestry; fails if any part does not exist.
    pub async fn authz_resolve(
        &self,
        entity: &forge_core::EntityRef,
    ) -> forge_core::DomainResult<forge_core::ResourceRef> {
        use forge_core::ports::ResourceResolver;
        self.store.resolve(entity).await
    }
}
