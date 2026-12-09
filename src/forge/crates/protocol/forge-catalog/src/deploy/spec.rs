//! The `forge.deploy.yaml` document: its limits and typed sections.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::Secs;
use crate::apps::Runtime;

pub const API_VERSION: &str = "forge/v1";
pub const KIND: &str = "Deployment";
/// Largest deployment document accepted.
pub const MAX_DOC_BYTES: usize = 256 * 1024;
/// Host ports slots are given (one per published port per slot).
pub const SLOT_PORTS: std::ops::RangeInclusive<u16> = 20_000..=29_999;
/// Most nodes one deployment rolls out to.
pub const MAX_NODES: usize = 200;
/// Most canary steps.
pub const MAX_STEPS: usize = 20;

// ---- the document -----------------------------------------------------------------

/// `forge.deploy.yaml`: one release of one service in one environment.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeploymentDoc {
    /// `forge/v1`.
    pub api_version: String,
    /// `Deployment`.
    pub kind: String,
    pub metadata: Metadata,
    pub spec: DeploySpec,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Metadata {
    /// The service's name (created on first apply).
    pub name: String,
    /// The environment's slug (`prod`, `staging`, …).
    pub environment: String,
    /// Free text shown with the release.
    #[serde(default)]
    pub description: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DeploySpec {
    pub runtime: Runtime,
    pub artifact: ArtifactSpec,
    /// Runtime fields of the service (`command`, `ports`, `volumes`,
    /// `listenPort`, `cpuMillis`, …); camelCase or snake_case.
    #[serde(default)]
    pub template: serde_json::Map<String, Value>,
    /// Plain environment variables. Secret values are never written here:
    /// list their names under `secrets` and set them on the service.
    #[serde(default)]
    pub env: BTreeMap<String, String>,
    /// Names of secret variables the service must already have.
    #[serde(default)]
    pub secrets: Vec<String>,
    #[serde(default)]
    pub placement: Option<PlacementSpec>,
    #[serde(default)]
    pub strategy: StrategySpec,
    #[serde(default)]
    pub health: HealthSpec,
    #[serde(default)]
    pub traffic: TrafficSpec,
    #[serde(default)]
    pub rollback: RollbackSpec,
    /// Per-environment changes, merged over `spec` (JSON merge patch) when
    /// the document is applied to that environment.
    #[serde(default)]
    pub overrides: BTreeMap<String, Value>,
}

/// What runs. Exactly one of `image`, `git` and `archive`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArtifactSpec {
    /// Container image: `registry/repo:tag`, `registry/repo@sha256:…`.
    #[serde(default)]
    pub image: Option<String>,
    /// `sha256:<64 hex>`: pins `image`.
    #[serde(default)]
    pub digest: Option<String>,
    #[serde(default)]
    pub git: Option<GitSpec>,
    #[serde(default)]
    pub archive: Option<ArchiveSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct GitSpec {
    /// `https://` clone URL.
    pub repo: String,
    /// Full 40-character commit SHA.
    pub commit: String,
    /// Folder inside the repository to run from.
    #[serde(default)]
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ArchiveSpec {
    /// `https://` URL of a `.tar.gz`, `.tgz` or `.zip`.
    pub url: String,
    /// Lower-case hex SHA-256 of the file.
    pub sha256: String,
    /// Leading path components to drop when unpacking (GitHub source archives: 1).
    #[serde(default)]
    pub strip_components: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct PlacementSpec {
    /// Node names or ids.
    #[serde(default)]
    pub nodes: Vec<String>,
    /// Node tags (`key: value`) a node must all have.
    #[serde(default)]
    pub node_selector: BTreeMap<String, String>,
    /// How many of the matching nodes (default: all).
    #[serde(default)]
    pub replicas: Option<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Strategy {
    /// Stop every copy, then start the new release everywhere: downtime.
    Recreate,
    /// Node by node (or batch by batch).
    #[default]
    Rolling,
    /// New release on every node next to the old, then all traffic at once.
    BlueGreen,
    /// New release next to the old, traffic shifted in weighted steps.
    Canary,
    /// Rolling, but each batch waits for an approval.
    Manual,
}

impl Strategy {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Recreate => "recreate",
            Self::Rolling => "rolling",
            Self::BlueGreen => "blue-green",
            Self::Canary => "canary",
            Self::Manual => "manual",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Replacement {
    /// Start the new copy next to the old, then switch and stop the old.
    #[default]
    StartFirst,
    /// Take the node out of traffic and stop the old copy first.
    StopFirst,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct StrategySpec {
    #[serde(default, rename = "type")]
    pub kind: Strategy,
    #[serde(default)]
    pub replacement: Replacement,
    /// Nodes updated at once (start-first).
    #[serde(default = "one")]
    pub max_surge: u32,
    /// Nodes out of traffic at once (stop-first).
    #[serde(default)]
    pub max_unavailable: u32,
    /// Overrides both: nodes per batch.
    #[serde(default)]
    pub batch_size: Option<u32>,
    /// Canary: traffic weights in order, each with a pause and gates.
    #[serde(default)]
    pub steps: Vec<CanaryStep>,
    #[serde(default)]
    pub approval: ApprovalSpec,
    /// Accept that a service with one node is down while it is replaced
    /// (stop-first on one node).
    #[serde(default)]
    pub allow_downtime: bool,
}

impl Default for StrategySpec {
    fn default() -> Self {
        Self {
            kind: Strategy::Rolling,
            replacement: Replacement::StartFirst,
            max_surge: 1,
            max_unavailable: 0,
            batch_size: None,
            steps: Vec::new(),
            approval: ApprovalSpec::default(),
            allow_downtime: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CanaryStep {
    /// Percent of traffic on the new release (1–100).
    pub weight: u32,
    /// How long to hold this weight before the next step.
    #[serde(default)]
    pub pause: Secs,
    /// Hold until someone approves.
    #[serde(default)]
    pub approval: bool,
    /// Fail the step (and roll back) when the new release misbehaves.
    #[serde(default)]
    pub analysis: Option<Analysis>,
}

/// Gates on the new release's traffic during a canary step, from the edge
/// nodes' traffic log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Analysis {
    /// Most 5xx answers, in percent of requests (`1` = 1 %).
    #[serde(default)]
    pub max_error_rate: Option<u32>,
    /// Slowest acceptable 95th percentile of upstream time, ms.
    #[serde(default)]
    pub max_p95_ms: Option<u32>,
    /// Fewer requests than this: the gate waits (up to the pause, then passes).
    #[serde(default = "twenty")]
    pub min_requests: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ApprovalSpec {
    /// Wait for an approval before traffic first moves to the new release.
    #[serde(default)]
    pub required: bool,
    /// Fail the deployment when nobody approved in time.
    #[serde(default = "day")]
    pub timeout: Secs,
}

impl Default for ApprovalSpec {
    fn default() -> Self {
        Self { required: false, timeout: day() }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct HealthSpec {
    /// Longest wait for a new copy to become ready.
    #[serde(default = "five_min")]
    pub startup_timeout: Secs,
    /// It must then stay ready this long before it gets traffic.
    #[serde(default = "half_min")]
    pub stabilization_period: Secs,
    /// The service's checks (`readiness`, `liveness`, `startup`,
    /// `defaultChecks`); leave out to keep the service's own.
    #[serde(default)]
    pub checks: Option<Value>,
}

impl Default for HealthSpec {
    fn default() -> Self {
        Self { startup_timeout: five_min(), stabilization_period: half_min(), checks: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct TrafficSpec {
    /// How long a copy taken out of traffic keeps running for requests in flight.
    #[serde(default = "half_min")]
    pub drain_timeout: Secs,
}

impl Default for TrafficSpec {
    fn default() -> Self {
        Self { drain_timeout: half_min() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct RollbackSpec {
    /// Go back to the previous release when the rollout fails.
    #[serde(default = "yes")]
    pub automatic: bool,
    /// Releases kept (older ones are deleted; never the current one).
    #[serde(default = "twenty")]
    pub retain_releases: u32,
}

impl Default for RollbackSpec {
    fn default() -> Self {
        Self { automatic: true, retain_releases: twenty() }
    }
}

const fn one() -> u32 {
    1
}
const fn twenty() -> u32 {
    20
}
const fn yes() -> bool {
    true
}
const fn day() -> Secs {
    Secs(86_400)
}
const fn five_min() -> Secs {
    Secs(300)
}
const fn half_min() -> Secs {
    Secs(30)
}
