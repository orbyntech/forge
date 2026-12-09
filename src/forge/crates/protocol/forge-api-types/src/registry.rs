//! Container registries (D-158): the body of adding or changing one.

use forge_core::registries::RegistryKind;
use serde::{Deserialize, Serialize};

/// Body of `POST /registries` and `PUT /registries/{id}`. `secret` is
/// write-only: no answer, log or audit entry carries it.
#[derive(Debug, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct RegistryBody {
    pub name: String,
    /// `docker_hub`, `ghcr`, `gitlab`, `ecr` or `custom`.
    #[cfg_attr(feature = "schema", schemars(with = "String"))]
    pub kind: RegistryKind,
    /// `host[:port]`, e.g. `ghcr.io`.
    pub host: String,
    #[serde(default)]
    pub username: String,
    /// Password or token. Required on create; absent on update keeps it
    /// (only while host, kind and user name stay the same).
    #[serde(default)]
    pub secret: Option<String>,
    /// Images may be pushed to it (also needs `registry.manage`).
    #[serde(default)]
    pub allow_push: bool,
}

#[cfg(test)]
mod tests;
