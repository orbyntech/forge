//! More time on a node after an access window closes (D-336).

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_api_types::remote_rules::Request;
use forge_core::access_windows::AccessTimes;
use forge_core::remote_requests::{MOST_EXTENSION_MINUTES, Need, RemoteRequest, RequestKind, Wanted};
use forge_core::{
    AccessRequest, Action, AuthzContext, EntityRef, Principal, ProfileAssignmentId, ServerId, UserId, audit_actions,
};
use forge_remote_policy::{NewRequest, extended, to_extend};

use super::requests::view_one;
use crate::api::areas::{Access, Remote, RemoteState};
use crate::api::audit_value::audit_value;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// What a request says it needs an approval for.
const RULE: &str = "More time after an access window";

/// When the person's access to the node begins and ends.
async fn times(state: &Remote, user: UserId, server: ServerId) -> ApiResult<AccessTimes> {
    let mfa = AuthzContext { mfa: true };
    let ask = AccessRequest::new(Principal::User(user), Action::TerminalOpen, EntityRef::server(server), mfa);

    Ok(state.authz.access_times(&ask).await?)
}

/// `POST /remote-access/extensions`: asks for more time on a node whose
/// access window closes, or closed within the last hour.
pub async fn request_extension(
    State(state): State<RemoteState>,
    caller: Caller,
    Json(req): Json<forge_api_types::remote_rules::Extend>,
) -> ApiResult<(StatusCode, Json<Request>)> {
    let server: ServerId = req.server_id.parse().map_err(|_| ApiError::bad_request("server_id is not an id"))?;
    let me = caller.session.user.id;

    if !(1..=MOST_EXTENSION_MINUTES).contains(&req.minutes) {
        return Err(ApiError::bad_request(format!("minutes: 1 to {MOST_EXTENSION_MINUTES}")));
    }

    // Somebody without a window here learns nothing about the node.
    let now = state.clock.now();
    let assignment = to_extend(&times(&state, me, server).await?, now).ok_or_else(|| {
        ApiError::conflict("you have no access window on this node that closes, or closed within the last hour")
    })?;
    let workspace = state.nodes.node(server).await?.workspace_id;
    let wanted = Wanted {
        requester: me,
        kind: RequestKind::Extension,
        server_id: Some(server),
        account: String::new(),
        container: None,
        command_sha256: None,
        stdin_sha256: None,
        tty: false,
        minutes: Some(req.minutes),
        assignment: Some(assignment),
    };
    let needs = vec![Need { rule: RULE.to_owned(), approvers: 1, group: None }];
    let new = NewRequest { workspace, wanted, command: None, stdin_bytes: 0, reason: Some(req.reason), needs };
    let (request, created) = state.approvals.ask(new).await?;

    if created {
        let details = audit_value(&request);
        caller.audit(audit_actions::REMOTE_REQUEST_CREATE, &EntityRef::server(server), Some(workspace), details).await;
    }

    Ok((StatusCode::CREATED, Json(view_one(&state, &caller, &request).await?)))
}

/// Whether the person still has the assignment, open or not.
fn holds(times: &AccessTimes, id: ProfileAssignmentId) -> bool {
    times.open.iter().any(|o| o.assignment == id) || times.closed.iter().any(|c| c.assignment == id)
}

/// Gives what an approved request asked for: the same profile on that node,
/// which ends by itself. The approval is used first, so that a second call
/// gives nothing.
pub(super) async fn give(state: &Remote, access: &Access, caller: &Caller, request: &RemoteRequest) -> ApiResult<()> {
    let gone = || ApiError::conflict("the access that was to be extended is gone");
    let wanted = &request.wanted;
    let (id, server) = wanted.assignment.zip(wanted.server_id).ok_or_else(gone)?;
    let _serial = access.access_lock.lock().await;
    let from = access.deps().store.list_assignments().await?.into_iter().find(|a| a.id == id).ok_or_else(gone)?;

    if !holds(&times(state, wanted.requester, server).await?, id) {
        return Err(gone());
    }

    let by = caller.principal().to_string();
    let new = extended(&from, request, by, state.clock.now()).ok_or_else(gone)?;

    if !state.approvals.take(request.id, &format!("assignment:{}", new.id)).await? {
        return Err(ApiError::conflict("this approval was used already"));
    }

    forge_identity::access::assign(access.deps(), &new).await?;
    let scope = EntityRef::server(server);
    caller.audit(audit_actions::ACCESS_ASSIGN, &scope, Some(request.workspace_id), audit_value(&new)).await;

    Ok(())
}
