//! Projects: `POST /projects` and `PUT /projects/{id}`.

use forge_core::model::ProjectColor;
use serde::{Deserialize, Serialize};

/// `POST /projects`: a new project in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateProject {
    /// Lower-case letters, digits and dashes, 1-63 characters; unique per workspace.
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// Who owns it (a team or a person), free text up to 100 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<String>,
    /// `blue`, `teal`, `green`, `violet`, `indigo`, `orange`, `amber` or `red`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub color: Option<ProjectColor>,
}

/// `PUT /projects/{id}`: only the fields given change. `owner` and `color`
/// sent as `null` are cleared.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateProject {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// `null` or `""` clears it.
    #[serde(default, deserialize_with = "crate::present::present", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub owner: Option<Option<String>>,
    /// `null` clears it (the console then picks a colour from the name).
    #[serde(default, deserialize_with = "crate::present::present", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub color: Option<Option<ProjectColor>>,
}

#[cfg(test)]
mod tests;
