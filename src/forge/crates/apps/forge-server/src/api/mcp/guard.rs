//! Checks around a change an agent asks for. Before anything is looked up
//! or queued, the connection's owner must be able to see the target (the
//! REST handler, and so Cedar, decides). Just before a direct change is
//! dispatched, its target must still be as safe as when the call was
//! decided.

use axum::http::StatusCode;
use forge_agents::{Target, TargetKind};
use forge_core::DomainResult;
use forge_core::model::AgentConnection;
use serde_json::{Map, Value};
use tower::ServiceExt as _;

use crate::api::areas::ConnectorsState;

use super::*;

/// The read tool that shows a target of `kind`, and its id argument.
const fn read_tool(kind: TargetKind) -> Option<(&'static str, &'static str)> {
    match kind {
        TargetKind::Stack => Some(("forge_get_stack", "stack")),
        TargetKind::Service => Some(("forge_get_service", "service")),
        TargetKind::None => None,
    }
}

/// What the target's own read route says about a change's target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sight {
    /// The owner may see it, or there is nothing to look at.
    Visible,
    /// The owner may not see it, or Forge could not tell.
    Hidden,
    /// The id is not one Forge could ever have given out.
    Malformed,
}

/// Whether the connection's owner may read the change's target. Asked of
/// the target's own read route with the agent's token, so the same Cedar
/// check as the console decides, before Forge resolves the target's
/// environment or queues an approval. An agent can therefore neither queue
/// requests for, nor learn the environment of, a resource its owner cannot
/// see. The change's own handler still authorizes the change itself when it
/// runs. A tool with no target, a call without the id (which its handler
/// refuses) and a target that does not exist (`404`, which the REST API
/// already tells this person) pass: the last is queued as an unknown
/// target, which names no environment. An id the route cannot even read
/// (`400`) is refused as such: nobody should be asked to approve it.
pub(crate) async fn owner_sees_target(
    router: &McpRouter,
    token: &str,
    c: &AgentConnection,
    t: &Tool,
    args: &Value,
) -> Sight {
    let (kind, id) = target_ref(t.name, args);

    let (Some((read, arg)), Some(id)) = (read_tool(kind), id) else {
        return Sight::Visible;
    };

    let Some(read) = tool(read) else {
        return Sight::Hidden;
    };

    let mut probe = Map::new();
    probe.insert(arg.to_owned(), Value::from(id));

    let Ok(req) = build_request(read, &Value::Object(probe), token, c) else {
        return Sight::Hidden;
    };

    match router.0.clone().oneshot(req).await {
        Ok(resp) => match resp.status() {
            StatusCode::NOT_FOUND => Sight::Visible,
            StatusCode::BAD_REQUEST => Sight::Malformed,
            s if s.is_success() => Sight::Visible,
            _ => Sight::Hidden,
        },
        Err(e) => match e {},
    }
}

/// Whether a direct change's target is still what it was when the call was
/// decided: the same environment, still unprotected, and still inside the
/// connection's scope. Checked after the change is recorded and right
/// before it is dispatched, which narrows the window in which protection
/// switched on by an administrator could be missed to the dispatch itself.
pub(crate) async fn still_direct(
    state: &ConnectorsState,
    c: &AgentConnection,
    t: &Tool,
    args: &Value,
    decided: &Target,
) -> DomainResult<bool> {
    let (kind, id) = target_ref(t.name, args);
    let now = state.agents.resolve(kind, id).await?;

    if now != *decided || !now.auto_safe() {
        return Ok(false);
    }

    match c.scope.as_ref() {
        Some(scope) => state.agents.in_scope(scope, &now).await,
        None => Ok(true),
    }
}
