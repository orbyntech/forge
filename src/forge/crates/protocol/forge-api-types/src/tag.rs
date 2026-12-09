//! Tags: the body of replacing an item's tags.

use serde::{Deserialize, Serialize};

/// Body of `PUT /tags/{kind}/{id}`: the item's new set of tags.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SetTags {
    pub tags: Vec<String>,
}

#[cfg(test)]
mod tests;
