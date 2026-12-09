//! Service accounts: the bodies of creating one and of disabling or
//! enabling it.

use serde::{Deserialize, Serialize};

/// `POST /service-accounts`: a new service account.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewServiceAccount {
    /// `[a-z0-9-]`, 3–40 characters; the account's username is `svc-<name>`.
    pub name: String,
    #[serde(default)]
    pub description: String,
    /// The accountable person (username or email); default: the caller.
    #[serde(default)]
    pub owner: Option<String>,
}

/// `PATCH /service-accounts/{id}`: only the fields given change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Change {
    #[serde(default)]
    pub disabled: Option<bool>,
}

#[cfg(test)]
mod tests;
