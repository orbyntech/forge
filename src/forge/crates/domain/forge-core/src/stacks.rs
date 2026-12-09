//! Compose stacks (issue #7): a compose document in an environment, kept as
//! revisions, deployed per node. The compose policy, placement and split
//! live in `forge_catalog::stacks` (shared with the node helper).

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::access::Principal;
use crate::clock::Timestamp;
use crate::error::DomainResult;
use crate::ids::{EnvironmentId, JobId, ServerId, StackId, WorkspaceId};

/// How a stack was made.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StackKind {
    /// Uploaded or pasted compose file.
    Compose,
    /// Made by **Create container** (one service; the compose is generated).
    Container,
}

impl StackKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Compose => "compose",
            Self::Container => "container",
        }
    }

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "compose" => Some(Self::Compose),
            "container" => Some(Self::Container),
            _ => None,
        }
    }
}

/// A stack. Its content lives in [`StackRevision`]s.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stack {
    pub id: StackId,
    pub workspace_id: WorkspaceId,
    pub environment_id: EnvironmentId,
    /// `[a-z0-9][a-z0-9_-]{0,62}`, unique in the environment.
    pub name: String,
    pub kind: StackKind,
    /// The node the stack was created from: services without placement run here.
    pub default_server: ServerId,
    /// Folder on each node; `None` for `/opt/forge/stacks/<environment>/<stack>`.
    pub dir: Option<String>,
    /// Latest revision number (1-based).
    pub revision: i64,
    /// Revision currently deployed (0: never).
    pub deployed_revision: i64,
    /// `.env` variables sealed with the vault envelope (JSON map), storage-internal.
    #[serde(default, skip_serializing)]
    pub env_sealed: Option<String>,
    /// Names of the `.env` variables (values are never returned).
    #[serde(default)]
    pub env_keys: Vec<String>,
    pub created_by: Principal,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// One saved version of a stack's compose document.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackRevision {
    pub stack_id: StackId,
    pub revision: i64,
    /// The compose document as uploaded (YAML).
    pub content: String,
    /// Lower-case hex SHA-256 of `content`.
    pub sha256: String,
    pub note: Option<String>,
    pub author: Principal,
    pub created_at: Timestamp,
}

/// A stack's part on one node.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StackNode {
    pub stack_id: StackId,
    pub server_id: ServerId,
    /// Services of this node's part.
    pub services: Vec<String>,
    /// Services started last time (the ticked ones and their dependencies).
    pub selected: Vec<String>,
    pub revision: i64,
    /// `pending`, `deploying`, `deployed`, `failed`, `removing`, `stopping`,
    /// `starting` or `pulling`.
    pub status: crate::model::StackNodeStatus,
    /// Last `docker compose ps` (normalized), as JSON.
    pub state: serde_json::Value,
    pub last_job_id: Option<crate::ids::JobId>,
    pub last_error: Option<String>,
    pub updated_at: Timestamp,
    /// The images the last deploy ran on this node, resolved (`.env`
    /// applied, pins included). `None` for parts deployed before they were
    /// recorded.
    pub images: Option<Vec<String>>,
}

/// Stacks, their revisions and per-node parts.
#[async_trait]
pub trait StackRepository: Send + Sync + std::fmt::Debug {
    /// Inserts a stack and its first revision.
    async fn create_stack(&self, stack: &Stack, first: &StackRevision) -> DomainResult<()>;
    /// Updates the stack row (name, dir, revision counters, env).
    async fn put_stack(&self, stack: &Stack) -> DomainResult<()>;
    /// Claims an edit of the stack: sets `updated_at` to `now` only when it
    /// still is `seen`. `false`: someone changed the stack since it was read
    /// (optimistic concurrency for `PUT /stacks/{id}`).
    async fn claim_stack_edit(&self, id: StackId, seen: Timestamp, now: Timestamp) -> DomainResult<bool>;
    /// Records the revision a deploy put on its nodes, and nothing else.
    async fn set_deployed_revision(&self, id: StackId, revision: i64) -> DomainResult<()>;
    async fn get_stack(&self, id: StackId) -> DomainResult<Option<Stack>>;
    async fn stack_by_name(&self, environment: EnvironmentId, name: &str) -> DomainResult<Option<Stack>>;
    async fn list_stacks(&self, environment: Option<EnvironmentId>) -> DomainResult<Vec<Stack>>;
    /// Deletes the stack, its revisions and node parts.
    async fn delete_stack(&self, id: StackId) -> DomainResult<()>;
    /// Adds the next revision and bumps `stack.revision` atomically; returns its number.
    async fn add_revision(&self, rev: &StackRevision) -> DomainResult<i64>;
    async fn get_revision(&self, stack: StackId, revision: i64) -> DomainResult<Option<StackRevision>>;
    /// Revisions newest first, without content.
    async fn list_revisions(&self, stack: StackId) -> DomainResult<Vec<StackRevision>>;
    async fn put_node(&self, node: &StackNode) -> DomainResult<()>;
    async fn list_nodes(&self, stack: StackId) -> DomainResult<Vec<StackNode>>;
    /// Parts on one server (the node's Containers view).
    async fn nodes_on_server(&self, server: ServerId) -> DomainResult<Vec<StackNode>>;
    async fn delete_node(&self, stack: StackId, server: ServerId) -> DomainResult<()>;
}

/// One published port of a node's part in a stack's plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedPort {
    /// The compose service that publishes it.
    pub service: String,
    /// The host port, as the compose file gives it.
    pub published: String,
    /// The container port, as the compose file gives it.
    pub target: String,
    /// `tcp` or `udp`, empty when the file names none.
    pub protocol: String,
    /// The bound host address, empty when the file names none.
    pub host_ip: String,
}

/// The published ports of one node's part in a stack's plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlannedNodePorts {
    pub server_id: ServerId,
    pub ports: Vec<PlannedPort>,
}

/// A pulling redeploy of a stack's latest revision, as its tag watch
/// starts it.
#[derive(Debug, Clone, Copy)]
pub struct StackRedeploy<'a> {
    /// Who the deploy jobs run as: the watch's owner.
    pub principal: &'a Principal,
    /// The fingerprint of the digests read; part of each job's idempotency key.
    pub digest: &'a str,
    /// Failed deploys of this fingerprint so far; part of the key too.
    pub attempt: u32,
    /// Image to digest: every node runs the same images.
    pub pins: &'a std::collections::BTreeMap<String, String>,
}

/// Why a stack redeploy did not start. The text is the watch's
/// `last_error` and the audit event's `reason`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct RedeployRefused(pub String);

/// Stack planning as the workloads area needs it (D-208, D-217): the
/// service-port catalogue reads the ports a stack publishes, and the stack
/// tag watch reads a stack's images and redeploys it. Implemented by
/// `forge-stacks`, so the workloads crate does not name it.
#[async_trait]
pub trait StackPlans: Send + Sync + std::fmt::Debug {
    /// The images of the stack's latest revision with its `.env` applied,
    /// one each, sorted.
    async fn images(&self, stack: &Stack) -> DomainResult<Vec<String>>;

    /// The published ports of each node's part in the plan of `revision`
    /// in the environment named `environment`. `None` when the revision is
    /// missing or does not plan.
    async fn published_ports(&self, stack: &Stack, revision: i64, environment: &str) -> Option<Vec<PlannedNodePorts>>;

    /// Plans the stack's latest revision and submits a pulling deploy on
    /// every node of the plan. Everything is checked before anything starts.
    async fn redeploy(&self, stack: &Stack, req: StackRedeploy<'_>) -> Result<Vec<JobId>, RedeployRefused>;
}

/// Approved, writable directory roots on a node (bind mounts may use them).
pub async fn bind_roots(files: &dyn crate::files::FileRepository, server: ServerId) -> Vec<String> {
    files
        .list_roots(server)
        .await
        .unwrap_or_default()
        .into_iter()
        .filter(|r| !r.read_only)
        .filter_map(|r| match r.spec {
            crate::files::RootSpec::Dir { base } => Some(base.to_string()),
            _ => None,
        })
        .collect()
}
