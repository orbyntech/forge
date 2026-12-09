//! Reads from the server: the network, a suggestion and the wait for nodes to settle.

use std::time::{Duration, Instant};

use forge_api_types::fabric::SuggestInput;
use serde_json::Value;

use super::render::{NODE_COLS, node_rows};
use super::views::{FabricView, NodeStatus, Suggestion};
use crate::Global;
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::support::lookup::enc;

pub(super) async fn view(api: &mut Api, id: &str) -> Result<(Value, FabricView)> {
    let raw = api.get(&format!("/api/v1/clusters/{}/fabric", enc(id))).await?;
    let parsed = serde_json::from_value(raw.clone())
        .map_err(|e| CliError::new(Exit::General, format!("the server's cluster network answer: {e}")))?;

    Ok((raw, parsed))
}

/// The body of `POST /api/v1/clusters/{id}/fabric/suggest`.
pub(super) fn suggest_body(prefix: u8) -> Result<Value> {
    Ok(serde_json::to_value(SuggestInput { prefix, name: None })?)
}

pub(super) async fn suggestion(api: &mut Api, id: &str, prefix: u8) -> Result<(Value, Suggestion)> {
    let raw = api.post(&format!("/api/v1/clusters/{}/fabric/suggest", enc(id)), &suggest_body(prefix)?).await?;
    let parsed = serde_json::from_value(raw.clone())
        .map_err(|e| CliError::new(Exit::General, format!("the server's suggestion: {e}")))?;

    Ok((raw, parsed))
}

/// Polls until every member reports `ok` or `failed`; a failed node makes
/// the command fail (exit 10), the deadline exit 8.
pub(super) async fn wait_settled(g: &Global, api: &mut Api, cluster: &str, id: &str, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;

    loop {
        let (raw, v) = view(api, id).await?;
        let states: Vec<(String, NodeStatus)> =
            v.members.iter().map(|m| (m.name.clone(), v.node_status(&m.id))).collect();
        let settled = states.iter().all(|(_, s)| matches!(s.state.as_deref(), Some("ok" | "failed")));

        if settled {
            let failed: Vec<String> = states
                .iter()
                .filter(|(_, s)| s.state.as_deref() == Some("failed"))
                .map(|(n, s)| format!("{n}: {}", s.error.as_deref().unwrap_or("failed")))
                .collect();

            if g.output.is_machine() {
                out::result(g.output, &raw, None);
            } else {
                out::result(g.output, &Value::Array(node_rows(&v)), Some(NODE_COLS));
            }

            if failed.is_empty() {
                return Ok(());
            }

            return Err(CliError::new(
                Exit::JobFailed,
                format!("the network of cluster {cluster} failed on {}", failed.join("; ")),
            )
            .with_code("network_failed"));
        }

        if Instant::now() >= deadline {
            return Err(CliError::new(
                Exit::Timeout,
                format!(
                    "some nodes of cluster {cluster} have not settled; the server keeps trying (check with `forge clusters network get {cluster}`)"
                ),
            ));
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}
