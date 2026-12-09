//! Docker: the body of a container operation on a node.

use serde::{Deserialize, Serialize};

/// Body of `POST /servers/{id}/containers`: one operation, `op`, on the
/// node's containers. Fields an operation does not use are left out (the
/// schema still names their defaults).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ContainerRequest {
    pub op: String,
    #[serde(default)]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "schema", schemars(extend("default" = "")))]
    pub image: String,
    #[serde(default, skip_serializing_if = "is_zero")]
    #[cfg_attr(feature = "schema", schemars(extend("default" = 0)))]
    pub tail: u32,
    /// `logs`: lines after this Unix time (decimal seconds), for live follow.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    #[cfg_attr(feature = "schema", schemars(extend("default" = "")))]
    pub since: String,
    /// `inspect`: also return environment values (`result.env`, `[{key,
    /// value}]`). Needs `container.inspect_env` (MFA) and an agent that
    /// supports it; the values are not stored with the job.
    #[serde(default)]
    pub reveal_env: bool,
    /// `runtime`: the containers (ids or names, 1 to 100) whose network
    /// addresses, CPU and memory to read in one call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    #[cfg_attr(feature = "schema", schemars(extend("default" = [])))]
    pub ids: Vec<String>,
}

/// `tail` is left out when 0, its default.
const fn is_zero(n: &u32) -> bool {
    *n == 0
}

#[cfg(test)]
mod tests;
