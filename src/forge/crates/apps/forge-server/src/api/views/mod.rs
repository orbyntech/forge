//! Response views that add fields to a stored record. Each one flattens the
//! record, so the JSON has the record's fields plus the extra ones.

use forge_core::WorkspaceId;
use forge_core::model::{ApiKey, Server};
use serde::Serialize;
use serde_json::Value;

use crate::names::NameRow;

/// A node with its facts and tags; `dns` only on the single-node read.
#[derive(Debug, Serialize)]
pub struct ServerView {
    #[serde(flatten)]
    pub server: Server,
    pub facts: Value,
    pub tags: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dns: Option<Value>,
}

/// A new API token with its secret, shown this once.
#[derive(Debug, Serialize)]
pub struct CreatedToken {
    #[serde(flatten)]
    pub key: ApiKey,
    pub secret: String,
}

/// A fleet name with the workspace it belongs to.
#[derive(Debug, Serialize)]
pub struct WorkspaceName {
    #[serde(flatten)]
    pub row: NameRow,
    pub workspace_id: WorkspaceId,
}

#[cfg(test)]
mod tests;
