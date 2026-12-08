//! Local names (D-084): the bodies of a node's DNS label and the fleet's
//! name suffix.

use serde::{Deserialize, Serialize};

/// Body of `PUT /servers/{id}/dns-name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DnsNameRequest {
    /// The node's DNS label (`web-1`); empty goes back to the label derived
    /// from its console name or hostname.
    pub label: String,
}

/// Body of `PUT /names/suffix`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SuffixRequest {
    /// The new suffix (`lab.local`, `home.arpa`, `corp.internal`); empty
    /// clears the runtime setting and goes back to the config file's value.
    pub suffix: String,
}

#[cfg(test)]
mod tests;
