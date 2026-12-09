//! Fleet-wide local names (D-084).
//!
//! Every enrolled node gets the names of its workspace's nodes and services
//! in a marked block of its hosts file:
//!
//! * a node: `<label>.<cluster>.<suffix>` in a cluster, `<label>.<suffix>`
//!   outside one;
//! * a service with an active instance: `<app>.<ns>.<cluster>.<suffix>`
//!   (`<app>.<ns>.<suffix>` without a cluster), one line per node running it.
//!
//! A node's label is the one a user set (`node_names`, unique in the
//! workspace) or one derived from its console name or hostname; derived
//! labels that collide get `-<first 6 of the id>`. Addresses are the mesh
//! address when both ends are in the same fabric, otherwise the address the
//! server sees the node's agent connect from (never what a node says about
//! itself). Ports come from the stored app specs.
//!
//! Sync: the lists are rebuilt every pass, and [`DEBOUNCE`] after a rename or
//! a change that calls [`poke`] (a burst of pokes makes one pass). A pass
//! reads each table once for the whole fleet, and nodes that see the same
//! names share one list. A node whose list changed (at most once per
//! [`CHANGE_GAP`]), that reconnected or that has not been sent its list for
//! [`RESEND`] (plus up to a fifth of it, drawn per send) gets a signed
//! `names` command on its next heartbeat. A pass that finds many nodes due
//! spreads their sends over [`CHANGE_GAP`], so their held polls do not all
//! end together (a fleet would then poll in step, D-214). The agent
//! replaces only its block, so a resend is a no-op on the node.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::net::{IpAddr, Ipv4Addr};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use forge_catalog::fabric::Cidr;
use forge_catalog::fabric::{Lease, LeaseKind};
use forge_catalog::names::{
    NameEntry, PublishedPort, RecordInput, Records, SrvPort, build_records, first_container_port, label_from,
    published_port,
};
use forge_core::model::{AgentStatus, Server, Service, ServiceInstance};
use forge_core::ports::{ClusterRepository, FabricRepository, ServerRepository, ServiceRepository, TenancyRepository};
use forge_core::tags::FactsRepository;
use forge_core::{ClusterId, ServerId, ServiceId, WorkspaceId};
use forge_proto::Command;
use forge_proto::messages::HostNames;
use serde::Serialize;
use tokio::sync::{Notify, watch};

use crate::state::AppState;

/// Who signs the command (visible in the agent's log).
pub const SYSTEM_PRINCIPAL: &str = "system:names";
/// A pass over the fleet this often (and on [`poke`]).
const TICK: Duration = Duration::from_secs(30);
/// Resend an unchanged list this often (repairs a hand-edited hosts file
/// and a container restarted since; the node skips an unchanged file).
const RESEND: Duration = Duration::from_secs(10 * 60);
/// A burst of pokes (a fleet enrolling or reconnecting) waits this long and
/// becomes one pass.
const DEBOUNCE: Duration = Duration::from_secs(2);
/// A changed list is sent at most this often per node; the last change in a
/// burst still goes out on the next heartbeat or pass after the gap.
const CHANGE_GAP: Duration = Duration::from_secs(10);
/// Longest wait after failures before trying again.
const MAX_BACKOFF_MS: i64 = 60 * 60 * 1000;

// ------------------------------------------------------------- labels

use forge_nodes::names::labels::cluster_labels;
pub use forge_nodes::names::labels::{
    NodeLabel, StoredLabels, derived_label, environment_slug, free_label, node_labels,
};
pub use forge_nodes::names::suffix::{NameSuffix, SUFFIX_KEY, SuffixSource};

/// A workspace's stored labels.
pub async fn stored_labels(state: &crate::platform::Platform, ws: WorkspaceId) -> Result<StoredLabels, String> {
    forge_nodes::names::stored_labels(&state.store, ws).await.map_err(|e| e.to_string())
}

mod fleet;
mod records;
mod rows;
mod sync;

pub use fleet::*;
pub use records::*;
pub use rows::*;
pub use sync::*;

#[cfg(test)]
mod tests;
