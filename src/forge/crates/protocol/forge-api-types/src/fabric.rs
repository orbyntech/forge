//! Cluster networks: the body of asking for a subnet and domain suggestion.

use serde::{Deserialize, Serialize};

/// Body of `POST /clusters/{id}/fabric/suggest` and `POST /fabric/suggest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SuggestInput {
    /// 16 (class B sized, default) or 24 (class C sized).
    #[serde(default = "default_prefix")]
    pub prefix: u8,
    /// Cluster name for the default domain (the new-cluster wizard has no id yet).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(extend("default" = null)))]
    pub name: Option<String>,
}

const fn default_prefix() -> u8 {
    16
}

#[cfg(test)]
mod tests;
