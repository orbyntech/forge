//! The use of break-glass, and its review (D-336).

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_api_types::remote_rules::{BreakGlass as View, Named};
use forge_core::remote_requests::BreakGlass;
use forge_core::{Action, EntityRef, audit_actions};
use forge_remote_policy::{Names, readable};
use serde::Deserialize;

use super::place;
use super::requests::by_a_person;
use crate::api::areas::RemoteState;
use crate::api::audit_value::audit_value;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

const MOST: u32 = 200;

fn view(b: &BreakGlass, names: &Names) -> View {
    let user = |id: forge_core::UserId| Named { kind: "user".into(), id: id.to_string(), name: names.user(id) };

    View {
        session: b.session.clone(),
        user: user(b.user_id),
        node: place(names, &EntityRef::server(b.server_id)),
        account: b.account.clone(),
        kind: b.kind.as_str().to_owned(),
        command: b.command.as_deref().map(|c| readable(c).text),
        reason: b.reason.clone(),
        at: b.at.0,
        reviewed_by: b.reviewed_by.map(user),
        reviewed_at: b.reviewed_at.map(|t| t.0),
        note: b.note.clone(),
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct BreakGlassQuery {
    /// Only what nobody reviewed yet.
    #[serde(default)]
    pub open: bool,
    /// 1 to 200, default 50.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `GET /remote-access/break-glass`: on nodes where you have
/// `remote.approve`, and your own; the newest first.
pub async fn list_break_glass(
    State(state): State<RemoteState>,
    caller: Caller,
    Query(q): Query<BreakGlassQuery>,
) -> ApiResult<Json<Vec<View>>> {
    let entries = state.approvals.repository().break_glass(q.open, q.limit.unwrap_or(50).clamp(1, MOST)).await?;
    let nodes = entries.iter().map(|b| EntityRef::server(b.server_id)).collect();
    let may = caller.can_many_once_verified(Action::RemoteApprove, nodes).await;
    let names = state.directory.names().await?;
    let me = caller.session.user.id;

    Ok(Json(entries.iter().zip(may).filter(|(b, ok)| *ok || b.user_id == me).map(|(b, _)| view(b, &names)).collect()))
}

/// `POST /remote-access/break-glass/{session}/review` (`remote.approve` on
/// the node, MFA; not for your own, and not with an API key).
pub async fn review_break_glass(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(session): Path<String>,
    Json(req): Json<forge_api_types::remote_rules::Review>,
) -> ApiResult<Json<View>> {
    let entry = state.approvals.repository().get_break_glass(&session).await?;
    let entry = entry.ok_or_else(|| ApiError::not_found("break-glass entry not found"))?;
    let node = EntityRef::server(entry.server_id);
    by_a_person(&caller, audit_actions::REMOTE_BREAK_GLASS_REVIEW, &node).await?;
    caller.authorize(Action::RemoteApprove, node.clone()).await?;
    let entry = state.approvals.review(&session, caller.session.user.id, &req.note).await?;
    let details = audit_value(&entry);
    caller.audit(audit_actions::REMOTE_BREAK_GLASS_REVIEW, &node, Some(entry.workspace_id), details).await;

    Ok(Json(view(&entry, &state.directory.names().await?)))
}
