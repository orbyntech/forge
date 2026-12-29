//! Response views that add fields to a stored record. Each one flattens the
//! record, so the JSON has the record's fields plus the extra ones.

use forge_core::WorkspaceId;
use forge_core::alerts::AlertRule;
use forge_core::model::{ApiKey, Server};
use serde::Serialize;
use serde_json::Value;

use forge_nodes::names::NameRow;

/// A node with its facts and tags; `dns` only on the single-node read.
#[derive(Debug, Serialize)]
pub struct ServerView {
    #[serde(flatten)]
    pub server: Server,
    /// The hostname the machine reports, when it is not `hostname` (D-293).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reported_hostname: Option<String>,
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

/// An alert rule with its condition in words (`> 85 for 30 min`); `null`
/// when the stored condition does not parse.
#[derive(Debug, Serialize)]
pub struct RuleView {
    #[serde(flatten)]
    pub rule: AlertRule,
    pub condition: Option<String>,
    /// How many of the rule's resources have current data; `null` for a rule
    /// about events.
    pub coverage: Option<forge_alerts::coverage::Coverage>,
}

#[cfg(test)]
mod tests;
