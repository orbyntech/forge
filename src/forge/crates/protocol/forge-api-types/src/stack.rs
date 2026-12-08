//! Compose stacks: the bodies of taking a stack down, running an action on
//! its services and planning a `forge.stack.yaml` document.

use forge_core::ServerId;
use serde::{Deserialize, Serialize};

/// Body of `POST /stacks/{id}/down`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DownInput {
    /// Also remove the stack's named volumes (their data is lost).
    #[serde(default)]
    pub volumes: bool,
    /// Only this node; default all.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub server_id: Option<ServerId>,
}

/// Body of `POST /stacks/{id}/services`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ServiceInput {
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub server_id: ServerId,
    /// `start`, `stop`, `restart` or `pull`.
    pub action: String,
    #[serde(default)]
    pub services: Vec<String>,
}

/// Body of `POST /stacks/plan`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PlanInput {
    /// The `forge.stack.yaml` text.
    pub document: String,
    /// The compose file's text (`spec.compose.file`); omitted with
    /// `spec.compose.inline`.
    #[serde(default)]
    pub compose: Option<String>,
    /// The `.env` file's text (`spec.compose.envFile`); omitted keeps the
    /// stored variables of an existing stack.
    #[serde(default)]
    pub env: Option<String>,
    /// Apply to this environment instead of `metadata.environment`.
    #[serde(default)]
    pub environment: Option<String>,
}

#[cfg(test)]
mod tests;
