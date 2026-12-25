//! Deployments: the bodies of `POST /deployments/validate`, `/plan`,
//! `/deployments` and of redeploying or rolling back a service, and the
//! answers of the deployments feed (`GET /deployments`, `/deployments/stats`).

use forge_core::deploy::{DeploymentKind, DeploymentState, Strategy};
use forge_core::deploy_feed::DeploySource;
use forge_core::{DeploymentId, EnvironmentId, JobId, ProjectId, ServiceId, StackId, Timestamp};
use serde::{Deserialize, Serialize};

/// `POST /deployments/validate`, `/plan` and `/deployments`: a deployment
/// document and the environment to apply it to.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DocInput {
    /// The `forge.deploy.yaml` text.
    pub yaml: String,
    /// Apply to this environment instead of `metadata.environment` (its
    /// `overrides` entry is merged in).
    #[serde(default)]
    pub environment: Option<String>,
    /// Release this image instead of `spec.artifact.image` (`nginx:1.28`, or
    /// with a digest). Containers only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<String>,
    /// Start a first side-by-side release although other services still use
    /// the container name it takes away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_name_change: bool,
}

/// `PUT /services/{id}/deploy-strategy`. What is left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct StrategyInput {
    /// **Deploy**, webhooks and watched tags roll out with the release
    /// strategy; `false`: they replace the copy in place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub follow: Option<bool>,
    /// The strategy they use from now on, instead of the last release's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub strategy: Option<Strategy>,
    /// Longest wait for a new copy to become ready.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub startup_timeout_secs: Option<u64>,
    /// How long it must then stay ready before it gets traffic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stabilization_secs: Option<u64>,
    /// How long the old copy keeps running to finish its requests.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drain_secs: Option<u64>,
    /// Follow it although other services still use the container name the
    /// first side-by-side release takes away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_name_change: bool,
}

/// `POST /services/{id}/deployments` and `/rollback`: the release to roll
/// out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReleaseInput {
    /// The release to roll out (rollback: default the one before the current).
    #[serde(default)]
    pub release: Option<i64>,
    /// As in [`DocInput`].
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub allow_name_change: bool,
}

/// One row of `GET /deployments`: a deploy of a service or a stack and
/// where it lives. The name, environment and project are `null` once the
/// service or stack is deleted.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeploymentRow {
    /// A release rollout's id (`GET /deployments/{id}`), or a deploy run's.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub id: DeploymentId,
    /// What started it: `release` (a release rollout), `manual` (a service
    /// deploy), `webhook`, `stack` (a stack deploy) or `tag_watch`.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub source: DeploySource,
    /// The service deployed; `null` for a stack deploy.
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub service_id: Option<ServiceId>,
    pub service_name: Option<String>,
    /// The stack deployed; `null` for a service deploy.
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub stack_id: Option<StackId>,
    pub stack_name: Option<String>,
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub environment_id: Option<EnvironmentId>,
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub project_id: Option<ProjectId>,
    /// `pending`, `running`, `paused`, `awaiting_approval`, `succeeded`,
    /// `failed`, `aborted` or `rolled_back`. Other sources than `release`
    /// take it from their jobs: `running` while one is queued or running,
    /// then `failed`, `aborted` (one was cancelled) or `succeeded`.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub status: DeploymentState,
    /// `apply`, `rollback` or `auto_rollback`; `null` unless `release`.
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub kind: Option<DeploymentKind>,
    /// The release number rolled out; `null` unless `release`.
    pub release: Option<i64>,
    /// The jobs the deploy submitted, in order; empty for `release` (its
    /// steps are `GET /deployments/{id}`).
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub jobs: Vec<JobId>,
    /// Who it ran as, as `user:<id>` (the audit log's actor form).
    pub principal: String,
    /// Epoch milliseconds.
    #[cfg_attr(feature = "schema", schemars(with = "i64"))]
    pub created_at: Timestamp,
    /// Epoch milliseconds; `null` while it runs.
    #[cfg_attr(feature = "schema", schemars(with = "Option<i64>"))]
    pub finished_at: Option<Timestamp>,
}

/// Deployments started in one bucket of time.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeploymentBucket {
    /// Start of the bucket, epoch milliseconds (UTC hour or day).
    pub t: i64,
    pub total: i64,
    /// Ended `failed`.
    pub failed: i64,
    /// Failed, then the previous release was put back (`rolled_back`).
    pub rolled_back: i64,
}

/// `GET /deployments/stats`: every bucket of the window, oldest first (at
/// most 200).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeploymentStats {
    pub buckets: Vec<DeploymentBucket>,
}

#[cfg(test)]
mod tests;
