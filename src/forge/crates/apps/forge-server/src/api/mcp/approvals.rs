//! Refusals of tool calls before they reach a handler. Queuing and the
//! records of changes are in [`super::changes`].

use forge_core::EntityRef;
use forge_core::model::{AgentConnection, AuditEvent, AuditOutcome};
use serde_json::json;

use crate::api::areas::ConnectorsState;

use super::changes::via;

/// Records a tool call the server refused before it reached a handler
/// (mode, scope, destructive, MFA, rate limit). Handlers audit their own
/// denials.
pub(crate) async fn denied(state: &ConnectorsState, c: &AgentConnection, tool: &str, reason: &str) {
    let actor = forge_core::Principal::User(c.user_id).to_string();
    let ev = AuditEvent::new(
        &actor,
        forge_core::audit_actions::MCP_TOOL_DENIED,
        EntityRef::platform(),
        AuditOutcome::Denied,
    )
    .with_details(json!({ "tool": tool, "reason": reason, "via": via(c) }));

    if let Err(e) = state.audit.append(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }
}
