//! What an agent reads back, and the record of its sensitive reads (D-290).

use axum::http::StatusCode;
use forge_core::EntityRef;
use forge_core::model::{AgentConnection, AuditEvent, AuditOutcome};
use serde_json::{Value, json};

use crate::api::areas::ConnectorsState;

use super::changes::via;
use super::*;

/// A REST result as an agent may see it: text decoded, cut to the tool's
/// allowed fields, secrets redacted (D-290, D-292). Direct calls and
/// approved requests' stored results both pass here.
pub(crate) fn agent_view(tool: &str, mut v: Value) -> Value {
    decode_text(&mut v);
    project(tool, &mut v);
    forge_agents::redact::redact(&mut v);

    v
}

/// Reads that return contents someone else wrote (files, logs, the audit
/// log): each call is audited when `[mcp] audit_reads` is on.
pub(crate) const SENSITIVE_READS: [&str; 4] =
    ["forge_read_file", "forge_search_files", "forge_search_logs", "forge_audit_log"];

/// How a sensitive read ended, for its audit entry.
pub(crate) struct ReadOutcome {
    pub status: StatusCode,
    pub bytes: usize,
}

/// Records a sensitive read: which tool, which node, how it ended and how
/// much it returned. Never the contents, the path or the query.
pub(crate) async fn read_audited(state: &ConnectorsState, c: &AgentConnection, t: &Tool, args: &Value, o: ReadOutcome) {
    let actor = forge_core::Principal::User(c.user_id).to_string();
    let outcome = if o.status.is_success() { AuditOutcome::Success } else { AuditOutcome::Failure };
    let node = args.get("node").and_then(Value::as_str).map(|n| n.chars().take(64).collect::<String>());
    let ev = AuditEvent::new(&actor, forge_core::audit_actions::MCP_TOOL_READ, EntityRef::platform(), outcome)
        .with_details(json!({
            "tool": t.name, "node": node, "http_status": o.status.as_u16(), "bytes": o.bytes, "via": via(c),
        }));

    if let Err(e) = state.audit.append(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }
}
