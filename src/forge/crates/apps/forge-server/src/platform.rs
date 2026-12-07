//! The handles every product area shares (refactor step S4): configuration,
//! the store, the clock, the job engine, the agent hub and command signer,
//! and the console address checks. `Services` holds one `Platform` and
//! dereferences to it, and each area's state holds the same `Arc`, so shared
//! helpers take `&Platform` instead of the whole server state.

use std::sync::Arc;

use forge_core::Clock;
use forge_core::allowed_hosts::AllowedHosts;
use forge_core::public_address::PublicAddress;
use forge_jobs::JobEngine;
use forge_proto::CommandSigner;
use forge_store::Store;

use crate::agent_hub::CommandQueue;
use crate::config::ServerConfig;

/// Handles shared by every area.
#[derive(Debug)]
pub struct Platform {
    pub config: ServerConfig,
    /// Store access ends area by area as each is extracted (S5 to S12).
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
