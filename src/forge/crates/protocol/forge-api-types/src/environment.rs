//! Environments: `PATCH /environments/{id}`, `POST /environments/{id}/promote`
//! and `POST /environments/{id}/redeploy`.

use forge_core::{EnvironmentId, JobId};
use serde::{Deserialize, Serialize};

/// `PATCH /environments/{id}`: only the fields given change. Turning
/// `protected` off needs an MFA-verified session (step-up).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateEnvironment {
    /// New name, 1-100 characters, unique in the environment's cluster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
    /// Stored and shown; nothing deploys on it yet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_deploy: Option<bool>,
}

/// `POST /environments/{id}/promote`: make the environment's services match
/// another environment's services file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PromoteEnvironment {
    /// The environment whose services are copied.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub from: EnvironmentId,
    /// Plan only: nothing is written and no job starts.
    #[serde(default)]
    pub dry_run: bool,
    /// Also remove the target's file-managed services the source no longer
    /// has (default `false`).
    #[serde(default)]
    pub prune: bool,
}

/// A service a redeploy left out, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SkippedService {
    pub service: String,
    pub reason: String,
}

/// The answer of `POST /environments/{id}/redeploy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Redeployed {
    /// Every job the redeploy started (deploys and runtime installs).
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub job_ids: Vec<JobId>,
    /// Services that were not deployed (not placed yet, adopted units, refused).
    #[serde(default)]
    pub skipped: Vec<SkippedService>,
}

#[cfg(test)]
mod tests;
