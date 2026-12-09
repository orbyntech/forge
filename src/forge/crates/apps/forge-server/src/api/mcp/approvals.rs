//! Queueing tool calls that need a person to approve them.

use forge_core::EntityRef;
use forge_core::model::{AgentConnection, AuditEvent, AuditOutcome};
use serde_json::{Value, json};

use crate::api::areas::ConnectorsState;

use super::*;

/// Requests waiting for approval per connection, at most.
pub(crate) const MAX_PENDING_APPROVALS: u64 = 10;
/// How long a person has to decide.
pub(crate) const APPROVAL_TTL_MS: i64 = 15 * 60 * 1000;
/// How long decided approvals stay listed (the audit log keeps the record).
pub(crate) const APPROVAL_RETENTION_MS: i64 = 90 * 24 * 60 * 60 * 1000;

/// Turns a change into a pending approval for the connection's owner
/// (D-073). Nothing runs until they approve it in the console.
/// Queues an approval; `console` is the console address the link names.
pub(crate) async fn queue(
    state: &ConnectorsState,
    c: &AgentConnection,
    t: &Tool,
    args: &Value,
    console: &str,
) -> Result<Value, (i64, String)> {
    use forge_core::ports::ApprovalRepository;

    let (method, uri, body) = match plan_request(t, args) {
        Ok(p) => p,
        Err(m) => return Ok(tool_error(m)),
    };

    // Expired requests no longer count against the limit; old decided ones go.
    let now = state.clock.now();
    state
        .store
        .sweep_approvals(now, forge_core::Timestamp(now.0 - APPROVAL_RETENTION_MS))
        .await
        .map_err(|e| (-32603, e.to_string()))?;
    let pending = state.store.count_pending(&c.id).await.map_err(|e| (-32603, e.to_string()))?;
    if pending >= MAX_PENDING_APPROVALS {
        denied(state, c, t.name, "too many requests waiting for approval").await;
        return Ok(tool_error("too many requests are waiting for approval; ask the person to decide them first"));
    }

    let a = forge_core::model::Approval {
        id: format!("ap_{}", forge_secrets::crypto::random_token::<12>()),
        kind: "mcp.tool".into(),
        user_id: c.user_id,
        connection_id: Some(c.id.clone()),
        requester: c.client_name.clone(),
        action: t.name.into(),
        request: json!({ "method": method.as_str(), "uri": uri, "body": body, "arguments": args }),
        summary: format!("{}: {method} {uri}", t.title),
        mfa_required: needs_mfa(t),
        status: forge_core::model::ApprovalStatus::Pending,
        created_at: now,
        expires_at: forge_core::Timestamp(now.0 + APPROVAL_TTL_MS),
        decided_by: None,
        decided_at: None,
        result: None,
        error: None,
    };
    state.store.create_approval(&a).await.map_err(|e| (-32603, e.to_string()))?;
    let actor = forge_core::Principal::User(c.user_id).to_string();
    let ev = AuditEvent::new(
        &actor,
        forge_core::audit_actions::MCP_APPROVAL_REQUEST,
        EntityRef::platform(),
        AuditOutcome::Success,
    )
    .with_details(json!({
        "approval": a.id, "tool": t.name, "summary": a.summary,
        "via": { "connector": c.client_name, "client_id": c.client_id, "connection": c.id, "mode": c.mode },
    }));

    if let Err(e) = state.audit.append(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }

    let url = format!("{console}/approvals?id={}", a.id);

    Ok(json!({
        "content": [{ "type": "text", "text": format!(
            "Waiting for approval {}: the person who connected you approves or denies it in the Forge console \
             ({url}). It expires in 15 minutes. Check the outcome with forge_approval_status.",
            a.id
        ) }],
        "structuredContent": { "approval_id": a.id, "status": "pending", "url": url, "expires_at": a.expires_at },
    }))
}

/// Records a tool call the server refused before it reached a handler
/// (mode, destructive, MFA, rate limit). Handlers audit their own denials.
pub(crate) async fn denied(state: &ConnectorsState, c: &AgentConnection, tool: &str, reason: &str) {
    let actor = forge_core::Principal::User(c.user_id).to_string();
    let ev = AuditEvent::new(
        &actor,
        forge_core::audit_actions::MCP_TOOL_DENIED,
        EntityRef::platform(),
        AuditOutcome::Denied,
    )
    .with_details(json!({
        "tool": tool, "reason": reason,
        "via": { "connector": c.client_name, "client_id": c.client_id, "connection": c.id, "mode": c.mode },
    }));

    if let Err(e) = state.audit.append(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }
}
