//! API keys: the body of a new personal access token, for oneself
//! (`POST /api-keys`) or for a service account
//! (`POST /service-accounts/{id}/tokens`).

use serde::{Deserialize, Serialize};

/// A personal access token, for oneself or for a service account. Unknown
/// fields are refused: a misspelt `restrictions` must not make a key with
/// all of its owner's access.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewKey {
    pub name: String,
    /// Days until expiry (1-3650); default 90.
    #[serde(default)]
    pub expires_days: Option<u32>,
    /// A key that never expires. Only when asked for explicitly; such keys
    /// are flagged in the lists.
    #[serde(default)]
    pub never_expires: bool,
    /// May run MFA-guarded actions without a prompt (D-097). Needs an
    /// MFA-verified session to create (unless MFA is off for the server)
    /// and `[security] allow_elevated_tokens`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    // Skipping `false` hides schemars' default; it is stated here instead.
    #[cfg_attr(feature = "schema", schemars(extend("default" = false)))]
    pub elevated: bool,
    /// Restrict the token (#13): it may do only these actions at these
    /// scopes, and never more than its owner holds at the time. Omitted:
    /// the token acts with all of its owner's access.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub restrictions: Option<Vec<NewTokenGrant>>,
}

/// One entry of a restricted token.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct NewTokenGrant {
    /// `<kind>:<id>`: workspace, cluster, project, environment, server or service.
    pub scope: String,
    /// Action names from `GET /access/catalog`.
    pub actions: Vec<String>,
}

#[cfg(test)]
mod tests;
