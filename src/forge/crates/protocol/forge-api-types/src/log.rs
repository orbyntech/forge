//! Logs: the bodies of `POST /logs/purge` and `POST /services/{id}/log-keys`.

use forge_core::ServiceId;
use serde::{Deserialize, Serialize};

/// Body of `POST /api/v1/logs/purge`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PurgeInput {
    /// Only this service's events. Without it every stored event goes,
    /// node and container lines included.
    #[serde(default)]
    #[cfg_attr(feature = "schema", schemars(with = "Option<String>"))]
    pub service_id: Option<ServiceId>,
    /// Only events before this time, epoch milliseconds.
    #[serde(default)]
    pub before: Option<i64>,
    /// Must be `true` to purge without `service_id`: the whole store.
    #[serde(default)]
    pub all: bool,
}

/// `POST /api/v1/services/{id}/log-keys`: a new log ingest key.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct NewLogKey {
    /// What sends with this key, e.g. `api-prod`. 1 to 80 characters.
    pub name: String,
}

#[cfg(test)]
mod tests;
