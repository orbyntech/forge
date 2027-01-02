//! Routing: how an edge reaches a site's targets (node addresses, fabric
//! addresses, service placements and Swarm routing meshes).

mod resolver;
mod table;

use std::sync::Arc;

use forge_core::deploy::DeploymentRepository;
use forge_core::ports::{
    ClusterProfileRepository, ClusterRepository, FabricRepository, ServerRepository, ServiceRepository, SiteRepository,
    TenancyRepository,
};
use forge_core::service_traffic::ServiceTrafficRepository;
use forge_core::swarm::SwarmRepository;

use crate::node_addresses::NodeAddresses;

pub(crate) use resolver::host_port;
pub use resolver::{Resolved, Resolver, Upstream, pick_address};
pub use table::table;

/// The routing ports: what a resolution pass and the cluster routing table
/// read.
#[derive(Debug, Clone)]
pub struct Routing {
    pub fabrics: Arc<dyn FabricRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub addresses: NodeAddresses,
    pub deployments: Arc<dyn DeploymentRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub swarms: Arc<dyn SwarmRepository>,
    pub sites: Arc<dyn SiteRepository>,
    pub profiles: Arc<dyn ClusterProfileRepository>,
    /// Which copies are unhealthy and held out of the endpoints (D-330).
    pub traffic: Arc<dyn ServiceTrafficRepository>,
}
