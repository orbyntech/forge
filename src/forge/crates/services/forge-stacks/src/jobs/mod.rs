//! The stacks area's job handlers.

use std::sync::{Arc, OnceLock};
use std::time::Duration;

use forge_core::Clock;
use forge_core::files::FileRepository;
use forge_core::node_commands::NodeCommands;
use forge_core::ports::{
    ClusterRepository, FabricRepository, JobRepository, ServerRepository, ServiceRepository, TenancyRepository,
};
use forge_core::registries::RegistryAccess;
use forge_core::stacks::StackRepository;
use forge_core::swarm::SwarmRepository;
use forge_core::tags::FactsRepository;
use forge_jobs::{JobEngine, JobHandler};
use forge_nodes::jobs::node_op::NodeOps;
use forge_proto::CommandSigner;
use forge_secrets::Envelope;

use crate::swarm_stacks::SwarmStacks;

pub mod stack;
pub mod stack_rollout;
pub mod swarm_stack;

/// What the stacks area's job handlers are built from.
#[derive(Debug)]
pub struct JobPorts {
    pub hub: Arc<dyn NodeCommands>,
    pub signer: Arc<CommandSigner>,
    /// Node commands with their outcome, for Swarm stack jobs.
    pub ops: NodeOps,
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub fabrics: Arc<dyn FabricRepository>,
    pub files: Arc<dyn FileRepository>,
    pub facts: Arc<dyn FactsRepository>,
    /// `[dns] listen` addresses (the second resolver tier).
    pub forge_dns: Vec<std::net::Ipv4Addr>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub stacks: Arc<dyn StackRepository>,
    pub services: Arc<dyn ServiceRepository>,
    pub job_records: Arc<dyn JobRepository>,
    pub swarms: Arc<dyn SwarmRepository>,
    pub swarm_stacks: Arc<SwarmStacks>,
    pub envelope: Envelope,
    pub clock: Arc<dyn Clock>,
    pub registries: Arc<dyn RegistryAccess>,
    /// Set once the engine exists; stack rollouts submit child jobs to it.
    pub engine: Arc<OnceLock<Arc<JobEngine>>>,
    /// How often a stack rollout checks its child jobs.
    pub rollout_poll: Duration,
}

/// The handlers of the `stack`, `stack.rollout` and `swarm.stack` jobs.
#[must_use]
pub fn handlers(p: JobPorts) -> Vec<Arc<dyn JobHandler>> {
    vec![
        Arc::new(swarm_stack::SwarmStackJob {
            ops: p.ops,
            stacks: p.swarm_stacks,
            store: p.stacks.clone(),
            swarms: p.swarms,
        }),
        Arc::new(stack::StackJob {
            hub: p.hub,
            signer: p.signer,
            servers: p.servers,
            clusters: p.clusters,
            fabrics: p.fabrics,
            files: p.files,
            facts: p.facts,
            forge_dns: p.forge_dns,
            tenancy: p.tenancy,
            stacks: p.stacks.clone(),
            apps: p.services,
            envelope: p.envelope,
            clock: p.clock,
            registries: p.registries,
        }),
        Arc::new(stack_rollout::StackRolloutJob {
            engine: p.engine,
            jobs: p.job_records,
            stacks: p.stacks,
            poll: p.rollout_poll,
        }),
    ]
}
