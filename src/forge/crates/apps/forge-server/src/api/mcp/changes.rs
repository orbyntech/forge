//! Changes an agent asks for: where they land, whether the connection may
//! reach them, and the record each one leaves (D-364 to D-368). The rules
//! are `forge_agents::AgentPolicy`'s; this module turns its answers into
//! MCP results.

use forge_agents::{Change, ChangeKind, Finish, Recorded, Target};
use forge_core::DomainError;
use forge_core::model::{AgentConnection, Approval, ApprovalStatus, AuditEvent, AuditOutcome};
use forge_core::{EntityRef, Principal};
use serde_json::{Value, json};

use crate::api::areas::ConnectorsState;

use super::*;

/// One change a call asks for.
pub(crate) struct Ask<'a> {
    pub tool: &'a Tool,
    pub args: &'a Value,
    pub target: &'a Target,
    pub key: Option<&'a str>,
}

/// What [`gate`] decided before any handler runs.
pub(crate) enum Gate {
    /// Go on; the target, when the call has one.
    Go(Option<Target>),
    /// Refused: answer with this.
    Refused(Value),
}

/// An internal failure as the agent sees it: logged here, never shown.
fn internal(tool: &str, e: &DomainError) -> (i64, String) {
    tracing::warn!(error = %e, tool, "MCP change bookkeeping failed");

    (protocol::INTERNAL_ERROR, "try again".into())
}

/// A domain refusal's message without its category prefix.
pub(crate) fn message(e: &DomainError) -> String {
    match e {
        DomainError::Invalid(m) | DomainError::Conflict(m) | DomainError::NotFound(m) => m.clone(),
        other => other.to_string(),
    }
}

/// Resolves a call's target from Forge's records and applies the
/// connection's scope (D-364, D-365). Reads of a scoped connection resolve
/// too, so a scope also limits what an agent can read.
pub(crate) async fn gate(
    state: &ConnectorsState,
    c: &AgentConnection,
    t: &Tool,
    args: &Value,
    verdict: Decision,
) -> Result<Gate, (i64, String)> {
    if c.scope.is_some() && !scoped_tool(t.name) {
        let why = "this tool is outside this connection's scope";
        denied(state, c, t.name, why).await;

        return Ok(Gate::Refused(tool_error(format!("{}: {why}", t.name))));
    }

    // Scoped lists have no single target; their results are cut instead.
    let scoped = c.scope.is_some() && t.name != "forge_approval_status" && !SCOPED_LISTS.contains(&t.name);
    let change = t.effect != Effect::Read && verdict != Decision::Refuse;

    if !scoped && !change {
        return Ok(Gate::Go(None));
    }

    let (kind, id) = target_ref(t.name, args);
    let target = state.agents.resolve(kind, id).await.map_err(|e| internal(t.name, &e))?;

    if let Some(scope) = c.scope.as_ref().filter(|_| scoped) {
        let inside = state.agents.in_scope(scope, &target).await.map_err(|e| internal(t.name, &e))?;

        if !inside {
            let why = "the target is outside this connection's scope";
            denied(state, c, t.name, why).await;

            return Ok(Gate::Refused(tool_error(format!("{}: {why}", t.name))));
        }
    }

    Ok(Gate::Go(Some(target)))
}

/// The record of one change, built from the planned REST request.
fn change<'a>(
    kind: ChangeKind,
    c: &'a AgentConnection,
    ask: &Ask<'a>,
    planned: &'a (axum::http::Method, String, Option<Value>),
) -> Change<'a> {
    Change {
        kind,
        connection: c,
        tool: ask.tool.name,
        title: ask.tool.title,
        method: planned.0.as_str(),
        uri: &planned.1,
        body: planned.2.as_ref(),
        arguments: ask.args,
        target: ask.target,
        subject: target_ref(ask.tool.name, ask.args),
        mfa_required: needs_mfa(ask.tool),
        operation_key: ask.key,
    }
}

fn key_reused() -> Value {
    tool_error(format!(
        "`{}` was already used for a different change; use a new key",
        forge_agents::operation_key::ARGUMENT
    ))
}

/// Turns a change into a pending approval for the connection's owner
/// (D-073). Nothing runs until they approve it in the console. A repeated
/// operation key answers with the first request (D-366).
pub(crate) async fn queue(
    state: &ConnectorsState,
    c: &AgentConnection,
    ask: Ask<'_>,
    console: &str,
) -> Result<Value, (i64, String)> {
    let planned = match plan_request(ask.tool, ask.args) {
        Ok(p) => p,
        Err(m) => return Ok(tool_error(m)),
    };

    let rec = change(ChangeKind::Queued, c, &ask, &planned);
    let recorded = state.agents.record(&rec).await.map_err(|e| internal(ask.tool.name, &e))?;

    let a = match recorded {
        Recorded::Created(a) => a,
        Recorded::Full => {
            denied(state, c, ask.tool.name, "too many requests waiting for approval").await;

            return Ok(tool_error("too many requests are waiting for approval; ask the person to decide them first"));
        }
        Recorded::Repeated(first) => return Ok(pending_answer(&first, console)),
        Recorded::KeyReused => return Ok(key_reused()),
    };

    let ev = AuditEvent::new(
        Principal::User(c.user_id).to_string(),
        forge_core::audit_actions::MCP_APPROVAL_REQUEST,
        EntityRef::platform(),
        AuditOutcome::Success,
    )
    .with_details(json!({
        "approval": a.id, "tool": ask.tool.name, "summary": a.summary, "target": ask.target,
        "via": via(c),
    }));

    if let Err(e) = state.audit.append(ev).await {
        tracing::error!(error = %e, "audit write failed");
    }

    Ok(pending_answer(&a, console))
}

/// What [`claim_direct`] decided.
pub(crate) enum Claimed {
    /// Run the change; the record's id.
    Run(String),
    /// Do not run: answer with this (an earlier run under the same key).
    Answer(Value),
}

/// Records a change that runs directly in auto mode as claimed before it
/// runs (D-368). A repeated operation key answers from the first change
/// and never runs it again.
pub(crate) async fn claim_direct(
    state: &ConnectorsState,
    c: &AgentConnection,
    ask: Ask<'_>,
    console: &str,
) -> Result<Claimed, (i64, String)> {
    let planned = match plan_request(ask.tool, ask.args) {
        Ok(p) => p,
        Err(m) => return Ok(Claimed::Answer(tool_error(m))),
    };

    let rec = change(ChangeKind::Direct, c, &ask, &planned);
    let recorded = state.agents.record(&rec).await.map_err(|e| internal(ask.tool.name, &e))?;

    let first = match recorded {
        Recorded::Created(a) => return Ok(Claimed::Run(a.id)),
        Recorded::Full => return Ok(Claimed::Answer(tool_error("this connection was disconnected"))),
        Recorded::KeyReused => return Ok(Claimed::Answer(key_reused())),
        Recorded::Repeated(first) => first,
    };

    let answer = match (&first.status, &first.result, &first.error) {
        (ApprovalStatus::Executed, Some(v), _) => tool_result(v.clone()),
        (ApprovalStatus::Failed, _, Some(e)) => tool_error(e.clone()),
        _ => pending_answer(&first, console),
    };

    Ok(Claimed::Answer(answer))
}

/// Records how a direct change ended. A failed write is logged, not
/// returned: the change already ran and the agent must hear its outcome.
pub(crate) async fn finish_direct(state: &ConnectorsState, id: Option<&str>, outcome: Finish<'_>) {
    let Some(id) = id else {
        return;
    };

    if let Err(e) = state.agents.finish(id, outcome).await {
        tracing::warn!(error = %e, approval = id, "recording an MCP change's outcome failed");
    }
}

/// What the agent hears about a queued approval: a new one, or the first
/// one asked for with the same operation key, in whatever state it is now.
pub(crate) fn pending_answer(a: &Approval, console: &str) -> Value {
    let url = format!("{console}/approvals?id={}", a.id);

    let text = if a.status == ApprovalStatus::Pending {
        format!(
            "Waiting for approval {}: the person who connected you approves or denies it in the Forge console \
             ({url}). It expires in 15 minutes. Check the outcome with forge_approval_status.",
            a.id
        )
    } else {
        format!("Change {} was asked for before and is {}. Check it with forge_approval_status.", a.id, a.status)
    };

    let mut structured = serde_json::Map::new();
    structured.insert("approval_id".into(), Value::from(a.id.as_str()));
    structured.insert("status".into(), Value::from(a.status.as_str()));
    structured.insert("url".into(), Value::String(url));
    structured.insert("expires_at".into(), Value::from(a.expires_at.0));

    TextResult::ok(text).with_structured(Value::Object(structured)).into_value()
}

/// The connection, as audit entries name it.
pub(crate) fn via(c: &AgentConnection) -> Value {
    json!({ "connector": c.client_name, "client_id": c.client_id, "connection": c.id, "mode": c.mode })
}
