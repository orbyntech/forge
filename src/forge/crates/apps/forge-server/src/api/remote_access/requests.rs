//! Requests that other people decide (D-336).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_api_types::remote_rules::{Decided, Named, Needed, Request};
use forge_core::login_grants::Grantee;
use forge_core::remote_requests::{Decision, RemoteRequest, RequestFilter, RequestKind, RequestStatus};
use forge_core::{Action, EntityRef, RemoteRequestId, ServerId, UserId, audit_actions};
use forge_remote_policy::{Names, NotYours, readable};
use serde::Deserialize;

use super::{extensions, place};
use crate::api::areas::{AccessState, Remote, RemoteState};
use crate::api::audit_value::audit_value;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

const MOST: u32 = 200;

/// Where it would happen. Without a node, the workspace decides.
fn at(r: &RemoteRequest) -> EntityRef {
    r.wanted.server_id.map_or_else(|| EntityRef::workspace(r.workspace_id), EntityRef::server)
}

fn user(names: &Names, id: UserId) -> Named {
    Named { kind: "user".into(), id: id.to_string(), name: names.user(id) }
}

/// What every view of one answer needs.
struct Viewer<'a> {
    state: &'a Remote,
    caller: &'a Caller,
    names: Names,
    decisions: Vec<Decision>,
    /// The environments of the nodes, and whether one is protected.
    nodes: HashMap<ServerId, (Vec<EntityRef>, bool)>,
}

impl<'a> Viewer<'a> {
    async fn new(state: &'a Remote, caller: &'a Caller, requests: &[RemoteRequest]) -> ApiResult<Self> {
        let ids: Vec<RemoteRequestId> = requests.iter().map(|r| r.id).collect();
        let mut nodes = HashMap::new();

        // A node that was removed has no environments any more.
        for s in state.nodes.all().await? {
            if requests.iter().any(|r| r.wanted.server_id == Some(s.id)) {
                nodes.insert(s.id, state.rules.environments_of(s.workspace_id, s.id).await?);
            }
        }

        Ok(Self {
            state,
            caller,
            names: state.directory.names().await?,
            decisions: state.approvals.repository().remote_decisions(&ids).await?,
            nodes,
        })
    }

    /// Why the caller cannot approve it now; `None` when they can.
    async fn not_yours(&self, r: &RemoteRequest, status: RequestStatus, may: bool) -> ApiResult<Option<String>> {
        let me = self.caller.session.user.id;

        if status != RequestStatus::Pending {
            return Ok(Some("it is not waiting for an answer".to_owned()));
        }

        if let Some(why) = self.state.approvals.not_theirs(r, me).await? {
            return Ok(Some(why.as_str().to_owned()));
        }

        if self.decisions.iter().any(|d| d.request == r.id && d.approver == me) {
            return Ok(Some("you decided this already".to_owned()));
        }

        Ok((!may).then(|| "you do not have `remote.approve` here".to_owned()))
    }

    async fn view(&self, r: &RemoteRequest, may: bool) -> ApiResult<Request> {
        let status = r.status_at(self.state.clock.now());
        let command = r.command.as_deref().map(readable);
        let not_yours = self.not_yours(r, status, may).await?;
        let (environments, protected) =
            r.wanted.server_id.and_then(|s| self.nodes.get(&s)).cloned().unwrap_or((Vec::new(), false));
        let group = |id| Named {
            kind: "group".into(),
            id: forge_core::GroupId::to_string(&id),
            name: self.names.grantee(Grantee::Group(id)),
        };

        Ok(Request {
            id: r.id.to_string(),
            kind: r.wanted.kind.as_str().to_owned(),
            status: status.as_str().to_owned(),
            requester: user(&self.names, r.wanted.requester),
            node: r.wanted.server_id.map(|s| place(&self.names, &EntityRef::server(s))),
            environments: environments.iter().map(|e| place(&self.names, e)).collect(),
            protected,
            account: r.wanted.account.clone(),
            container: r.wanted.container.clone(),
            unusual_characters: command.as_ref().is_some_and(|c| c.unusual),
            command: command.map(|c| c.text),
            command_sha256: r.wanted.command_sha256.clone(),
            stdin_bytes: r.stdin_bytes,
            stdin_sha256: r.wanted.stdin_sha256.clone(),
            tty: r.wanted.tty,
            minutes: r.wanted.minutes,
            reason: r.reason.clone(),
            needs: r
                .needs
                .iter()
                .map(|n| Needed { rule: n.rule.clone(), approvers: n.approvers, group: n.group.map(group) })
                .collect(),
            decisions: self
                .decisions
                .iter()
                .filter(|d| d.request == r.id)
                .map(|d| Decided {
                    by: user(&self.names, d.approver),
                    approve: d.approve,
                    note: d.note.clone(),
                    at: d.at.0,
                })
                .collect(),
            yours: not_yours.is_none(),
            not_yours,
            created_at: r.created_at.0,
            expires_at: r.expires_at.0,
            settled_at: r.settled_at.map(|t| t.0),
            used_at: r.used_at.map(|t| t.0),
            session: r.session.clone(),
        })
    }
}

pub(super) async fn view_one(state: &Remote, caller: &Caller, r: &RemoteRequest) -> ApiResult<Request> {
    let may = caller.can_many_once_verified(Action::RemoteApprove, vec![at(r)]).await == [true];

    Viewer::new(state, caller, std::slice::from_ref(r)).await?.view(r, may).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RequestsQuery {
    /// `pending`, `approved`, `used`, `denied`, `cancelled` or `expired`.
    #[serde(default)]
    pub status: Option<String>,
    /// Only your own.
    #[serde(default)]
    pub mine: bool,
    /// 1 to 200, default 50.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// `GET /remote-access/requests`: your own, and those on nodes where you
/// have `remote.approve`; the newest first.
pub async fn list_requests(
    State(state): State<RemoteState>,
    caller: Caller,
    Query(q): Query<RequestsQuery>,
) -> ApiResult<Json<Vec<Request>>> {
    let me = caller.session.user.id;
    let status = q
        .status
        .as_deref()
        .map(|s| RequestStatus::parse(s).ok_or_else(|| ApiError::bad_request("no such status")))
        .transpose()?;
    let filter = RequestFilter { requester: q.mine.then_some(me), status, limit: q.limit.unwrap_or(50).clamp(1, MOST) };
    let all = state.approvals.list(&filter).await?;
    let may = caller.can_many_once_verified(Action::RemoteApprove, all.iter().map(at).collect()).await;
    let (requests, may): (Vec<_>, Vec<_>) =
        all.into_iter().zip(may).filter(|(r, ok)| *ok || r.wanted.requester == me).unzip();
    let viewer = Viewer::new(&state, &caller, &requests).await?;
    let mut out = Vec::with_capacity(requests.len());

    for (r, may) in requests.iter().zip(may) {
        out.push(viewer.view(r, may).await?);
    }

    Ok(Json(out))
}

/// The request, for somebody who may see it. Anybody else hears that there
/// is none.
async fn seen(state: &Remote, caller: &Caller, id: RemoteRequestId) -> ApiResult<RemoteRequest> {
    let r = state.approvals.get(id).await?;
    let may = caller.can_many_once_verified(Action::RemoteApprove, vec![at(&r)]).await == [true];

    if may || r.wanted.requester == caller.session.user.id {
        Ok(r)
    } else {
        Err(ApiError::not_found("request not found"))
    }
}

/// `GET /remote-access/requests/{id}`.
pub async fn get_request(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<RemoteRequestId>,
) -> ApiResult<Json<Request>> {
    let r = seen(&state, &caller, id).await?;

    Ok(Json(view_one(&state, &caller, &r).await?))
}

/// Refuses a decision that no person makes at this moment: one through an
/// API key or token, or through an AI connector.
pub(super) async fn by_a_person(caller: &Caller, action: &str, at: &EntityRef) -> ApiResult<()> {
    if !caller.via_api_key() && !caller.approved_replay() {
        return Ok(());
    }

    let why = "sign in yourself to do this: an API key, a token or a connector cannot";
    caller.audit_denied(action, at, None, why).await;

    Err(ApiError::forbidden(why))
}

async fn decide(
    state: &Remote,
    caller: &Caller,
    id: RemoteRequestId,
    approve: bool,
    note: Option<&str>,
) -> ApiResult<RemoteRequest> {
    let r = seen(state, caller, id).await?;
    let action = if approve { audit_actions::REMOTE_REQUEST_APPROVE } else { audit_actions::REMOTE_REQUEST_DENY };
    by_a_person(caller, action, &at(&r)).await?;
    caller.authorize(Action::RemoteApprove, at(&r)).await?;

    match state.approvals.not_theirs(&r, caller.session.user.id).await? {
        // Their yes would count for nothing, but anybody may say no.
        Some(NotYours::Group) if !approve => {}
        Some(why) => {
            caller.audit_denied(action, &at(&r), Some(r.workspace_id), why.as_str()).await;

            return Err(ApiError::forbidden(why.as_str()));
        }
        None => {}
    }

    let decided = state.approvals.decide(id, caller.session.user.id, approve, note).await?;
    caller.audit(action, &at(&r), Some(r.workspace_id), audit_value(&decided)).await;

    Ok(decided)
}

/// `POST /remote-access/requests/{id}/approve` (`remote.approve` on the
/// node, MFA; not for your own request, and not with an API key).
pub async fn approve_request(
    State(state): State<RemoteState>,
    State(access): State<AccessState>,
    caller: Caller,
    Path(id): Path<RemoteRequestId>,
    Json(req): Json<forge_api_types::remote_rules::Decide>,
) -> ApiResult<Json<Request>> {
    let mut decided = decide(&state, &caller, id, true, req.note.as_deref()).await?;

    if decided.wanted.kind == RequestKind::Extension && decided.status == RequestStatus::Approved {
        extensions::give(&state, &access, &caller, &decided).await?;
        decided = state.approvals.get(id).await?;
    }

    Ok(Json(view_one(&state, &caller, &decided).await?))
}

/// `POST /remote-access/requests/{id}/deny` (`remote.approve` on the node,
/// MFA; not with an API key). One "no" ends the request.
pub async fn deny_request(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<RemoteRequestId>,
    Json(req): Json<forge_api_types::remote_rules::Decide>,
) -> ApiResult<Json<Request>> {
    let decided = decide(&state, &caller, id, false, req.note.as_deref()).await?;

    Ok(Json(view_one(&state, &caller, &decided).await?))
}

/// `POST /remote-access/requests/{id}/cancel`: takes your own request back.
pub async fn cancel_request(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<RemoteRequestId>,
) -> ApiResult<Json<Request>> {
    let r = seen(&state, &caller, id).await?;

    if r.wanted.requester != caller.session.user.id {
        return Err(ApiError::forbidden("only the person who asked can take it back; deny it instead"));
    }

    state.approvals.cancel(&r).await?;
    let r = state.approvals.get(id).await?;
    caller.audit(audit_actions::REMOTE_REQUEST_CANCEL, &at(&r), Some(r.workspace_id), audit_value(&r)).await;

    Ok(Json(view_one(&state, &caller, &r).await?))
}
