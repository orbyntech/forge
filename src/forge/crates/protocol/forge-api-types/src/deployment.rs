//! Deployments: the bodies of `POST /deployments/validate`, `/plan`,
//! `/deployments` and of redeploying or rolling back a service.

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
}

/// `POST /services/{id}/deployments` and `/rollback`: the release to roll
/// out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ReleaseInput {
    /// The release to roll out (rollback: default the one before the current).
    #[serde(default)]
    pub release: Option<i64>,
}

#[cfg(test)]
mod tests;
