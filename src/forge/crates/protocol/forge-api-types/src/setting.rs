//! Workspace settings: the body of `PUT /settings/{key}`.

use serde::{Deserialize, Serialize};

/// `PUT /settings/{key}`: the new value, one line.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SettingValue {
    pub value: String,
}

#[cfg(test)]
mod tests;
