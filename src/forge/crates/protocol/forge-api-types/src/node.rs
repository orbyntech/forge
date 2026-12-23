//! Nodes: the bodies of renaming, revoking and removing a node.

use serde::{Deserialize, Serialize};

/// Body of `PUT /servers/{id}/name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RenameRequest {
    /// New console name; empty restores the machine hostname.
    pub name: String,
}

/// Body of `PUT /servers/{id}/hostname`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct AcceptHostnameRequest {
    /// The hostname the node reports now (`reported_hostname`).
    pub hostname: String,
}

/// Revoking cuts a node off for good, so it is confirmed twice: the exact
/// hostname, and a fresh authenticator code when the user has MFA enrolled.
#[derive(Debug, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RevokeRequest {
    #[serde(default)]
    pub confirm_hostname: String,
    #[serde(default)]
    pub totp_code: Option<String>,
}

#[cfg(test)]
mod tests;
