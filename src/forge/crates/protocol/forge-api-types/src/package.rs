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
    /// An exact version from the package's version list, such as `17.7`, or
    /// one of its catalog channels, such as `stable`: the newest version the
    /// node knows of it.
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
    /// The exact build to install: the candidate the node reported, or a
    /// newer one of its version list.
    pub build: String,
    /// Confirms a new major version of a package that keeps data, such as a
    /// database: the update converts the data.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub accept_major: bool,
}

/// Body of `PUT /installations/{id}/update-notice`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "action", rename_all = "snake_case")]
pub enum NoticeChange {
    /// Hide this version; a newer one shows again.
    Skip { build: String },
    /// Hide the updates of this installation for 1 to 90 days.
    RemindLater { days: u8 },
    /// Show them again.
    Show,
}

/// Body of `POST /packages/{id}/versions/refresh`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RefreshVersionsRequest {
    /// The nodes to ask; empty asks every node the caller manages.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Vec<String>"))]
    pub server_ids: Vec<ServerId>,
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
