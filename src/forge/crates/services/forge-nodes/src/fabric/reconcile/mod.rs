//! Converges every cluster node to its fabric plan (WireGuard mesh), with
//! retries.
//!
//! Desired state lives in `cluster_fabrics`; this loop compares each member
//! node with it and runs idempotent agent commands until they match:
//!
//! 1. `install` WireGuard (skipped once the node reported a public key),
//! 2. `key` — the node creates its key pair and returns only the public key,
//! 3. `apply` — interface address, peers (direct / NAT / relay), routes.
//!
//! A failed node is retried with exponential back-off (30 s doubling up to
//! 15 min) and picked up again as soon as it is online. Healthy nodes are
//! re-applied every 10 minutes, which is a no-op when nothing changed and
//! repairs drift (an interface removed by hand, a reboot without the unit).
//! A node planned before some peers had keys is due again as soon as one of
//! those keys appears, and a pass that learned new keys runs again at once,
//! so a single **Apply network** on fresh nodes converges in one go.
//!
//! Commands run as `agent.command` jobs under the principal who last pressed
//! **Apply network** (with the MFA context of that request). The job runner
//! re-authorizes that principal before every step, so revoking their rights
//! stops the reconciler and the nodes show the denial.

mod exec;
mod hosts;
mod node_state;
mod pass;

use std::collections::HashSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use forge_core::node_jobs::{NodeJobError, NodeJobs};
use forge_core::ports::{ClusterRepository, FabricRepository, ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::tags::FactsRepository;
use forge_core::{Clock, ClusterId};
use forge_ingress::node_addresses::NodeAddresses;
use tokio::sync::watch;

pub use exec::StepError;
pub use node_state::{
    NETWORK_FAILED, NETWORK_OK, NETWORK_UNSUPPORTED, NETWORK_WAITING_BLOCK, NodeState, node_states, reset,
};

const TICK: Duration = Duration::from_secs(20);
const WAIT: Duration = Duration::from_secs(240);

/// Passes run back to back while they keep learning keys; every pass that
/// continues learned at least one, so this bounds even a large first apply.
const MAX_PASSES: usize = 4;

/// What the reconciler reads and acts through.
#[derive(Debug, Clone)]
pub struct ReconcilerPorts {
    pub fabrics: Arc<dyn FabricRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
    pub services: Arc<dyn ServiceRepository>,
    /// Node facts (the `docker_version` each node reports).
    pub facts: Arc<dyn FactsRepository>,
    /// How the members reach each other.
    pub addresses: NodeAddresses,
    /// Runs the fabric commands as jobs.
    pub jobs: Arc<dyn NodeJobs>,
    /// The API's text for a job that could not start (shown on the node).
    pub error_message: fn(NodeJobError) -> String,
    pub clock: Arc<dyn Clock>,
}

/// Keeps every cluster's members on their fabric plan.
#[derive(Debug)]
pub struct FabricReconciler {
    ports: ReconcilerPorts,
    /// Clusters with a pass running.
    running: Mutex<HashSet<ClusterId>>,
    /// Clusters whose membership changed while a pass was running: the
    /// running pass goes once more when it ends, so changes that land
    /// together are handled in one extra pass (debounce) and none is lost.
    again: Mutex<HashSet<ClusterId>>,
}

impl FabricReconciler {
    /// A reconciler with no pass running.
    #[must_use]
    pub fn new(ports: ReconcilerPorts) -> Self {
        Self { ports, running: Mutex::new(HashSet::new()), again: Mutex::new(HashSet::new()) }
    }

    /// Starts a pass over one cluster in the background.
    pub fn start(self: &Arc<Self>, cluster: ClusterId) {
        let me = self.clone();
        tokio::spawn(async move { me.reconcile_cluster(cluster).await });
    }

    /// Issue #24: a node joined or left these clusters (enroll, move, revoke).
    /// Every member of each affected fabric is marked due now and a pass starts
    /// in the background, so existing members pick up the new peer list at once
    /// instead of at their periodic recheck. Idempotent: it only resets
    /// schedules; the pass re-plans from stored state.
    pub async fn membership_changed(self: &Arc<Self>, clusters: &[ClusterId]) {
        let mut seen = HashSet::new();

        for &c in clusters {
            if !seen.insert(c) {
                continue;
            }

            let Ok(Some(mut rec)) = self.ports.fabrics.get_fabric(c).await else { continue };
            reset(&mut rec, None);

            if let Err(e) = self.ports.fabrics.put_fabric(&rec).await {
                tracing::warn!(error = %e, cluster = %c, "marking fabric members for resync failed");
                continue;
            }

            self.start(c);
        }
    }

    /// One pass over every fabric.
    pub async fn reconcile_all(&self) {
        let fabrics = match self.ports.fabrics.list_fabrics(None).await {
            Ok(f) => f,
            Err(e) => return tracing::warn!(error = %e, "listing fabrics failed"),
        };

        for f in fabrics {
            self.reconcile_cluster(f.cluster_id).await;
        }
    }

    /// One pass over one cluster (skipped if a pass is already running).
    pub async fn reconcile_cluster(&self, cluster: ClusterId) {
        {
            let Ok(mut r) = self.running.lock() else { return };
            if !r.insert(cluster) {
                if let Ok(mut a) = self.again.lock() {
                    a.insert(cluster);
                }

                return;
            }
        }

        loop {
            for _ in 0..MAX_PASSES {
                if !self.pass(cluster).await {
                    break;
                }
            }

            // Take the re-run flag and release the slot under the same lock
            // order as a caller that sets it, so a request is never dropped.
            let Ok(mut r) = self.running.lock() else { return };
            let rerun = self.again.lock().is_ok_and(|mut a| a.remove(&cluster));
            if !rerun {
                r.remove(&cluster);
                return;
            }
        }
    }

    /// Background loop: a pass over every fabric every 20 seconds.
    pub async fn run(self: Arc<Self>, mut shutdown: watch::Receiver<bool>) {
        let mut tick = tokio::time::interval(TICK);

        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = shutdown.changed() => break,
            }
            self.reconcile_all().await;
        }
    }
}
