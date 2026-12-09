//! Packages: the bodies of updating an installation, its update policy and
//! its actions.

use serde::{Deserialize, Serialize};

/// Body of `POST /installations/{id}/update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateRequest {
    /// The exact build to install: the candidate the node reported.
    pub build: String,
}

/// Body of `PUT /installations/{id}/policy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct PolicyRequest {
    pub update_policy: String,
}

/// Body of `POST /installations/{id}/actions`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ActionRequest {
    pub action: String,
}

#[cfg(test)]
mod tests;
