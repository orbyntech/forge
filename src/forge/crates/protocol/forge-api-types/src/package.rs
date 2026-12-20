//! Packages: the bodies of installing a package, updating an installation,
//! its update policy and its actions.

use std::collections::BTreeMap;

use forge_core::ServerId;
use serde::{Deserialize, Serialize};

/// Body of `POST /packages/install`: one package on 1 to 100 nodes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct InstallRequest {
    /// Package id from the catalog, such as `nginx`.
    pub package: String,
    /// One of the package's catalog versions, such as `stable`.
    pub version: String,
    /// Values for the package's parameters; missing keys take their default.
    #[serde(default)]
    pub params: BTreeMap<String, String>,
    /// The nodes to install on.
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub server_ids: Vec<ServerId>,
}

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
