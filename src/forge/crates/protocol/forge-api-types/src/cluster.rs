//! Clusters: `PATCH /clusters/{id}`.

use serde::{Deserialize, Serialize};

/// `PATCH /clusters/{id}`: only the fields given change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct UpdateCluster {
    /// Where the cluster runs, free text up to 64 characters; `null` or `""`
    /// clears it, absent leaves it unchanged.
    #[serde(default, deserialize_with = "crate::present::present", skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub region: Option<Option<String>>,
}

#[cfg(test)]
mod tests;
