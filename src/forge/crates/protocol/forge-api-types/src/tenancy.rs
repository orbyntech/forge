//! Tenancy and users: the bodies of creating a tenant and a local user.

use serde::{Deserialize, Serialize};

/// `POST /tenants`: a new tenant in the workspace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateNamed {
    pub name: String,
}

// Carries the initial password: derives only what the server's body had.
/// `POST /users`: a new local account with its initial password.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CreateUser {
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    #[serde(default)]
    pub display_name: String,
    pub password: String,
}

#[cfg(test)]
mod tests;
