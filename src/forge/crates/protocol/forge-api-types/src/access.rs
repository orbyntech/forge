//! Access profiles and groups: the bodies of creating, publishing and
//! duplicating a profile and of creating a group.

use serde::{Deserialize, Serialize};

/// `POST /access/profiles`: a new profile from a list of actions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewProfile {
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Action names from `GET /access/catalog`.
    pub actions: Vec<String>,
}

/// `POST /access/profiles/{id}/duplicate`: the name of the copy.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Duplicate {
    pub name: String,
}

/// `PUT /access/profiles/{id}`: the full action list of the new revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Publish {
    pub actions: Vec<String>,
    /// The revision the change is based on; another publish meanwhile gives
    /// `409`.
    pub expected_revision: u32,
}

/// `POST /access/groups`: a new, empty group.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewGroup {
    pub name: String,
    #[serde(default)]
    pub description: String,
}

#[cfg(test)]
mod tests;
