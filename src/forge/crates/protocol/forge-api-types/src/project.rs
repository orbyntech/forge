//! Projects: `POST /projects` and `PUT /projects/{id}`.

use serde::{Deserialize, Serialize};

/// `POST /projects`: a new project in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateProject {
    /// Lower-case letters, digits and dashes, 1-63 characters; unique per workspace.
    pub name: String,
    #[serde(default)]
    pub description: String,
}

/// `PUT /projects/{id}`: only the fields given change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateProject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

#[cfg(test)]
mod tests;
