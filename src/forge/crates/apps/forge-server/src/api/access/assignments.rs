//! Who holds which profile, and where.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_api_types::access::{NewWindow, WindowStatus};
use forge_authz::windows::Schedule;
use forge_core::access_windows::AccessWindow;
use forge_core::permissions::{PermissionRepository, ProfileAssignment, parse_scope};
use forge_core::ports::UserRepository;
use forge_core::{
    Action, DomainResult, EntityRef, GroupId, PermissionProfileId, ProfileAssignmentId, Timestamp, UserId,
};
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::{load, missing, names};
use crate::api::areas::AccessState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// An assignment, and where its access window stands.
#[derive(Debug, Serialize)]
pub struct AssignmentView {
    #[serde(flatten)]
    pub assignment: ProfileAssignment,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window_status: Option<WindowStatus>,
}

/// Where `window` stands at `now`.
pub(super) fn window_status(window: &AccessWindow, now: Timestamp) -> DomainResult<WindowStatus> {
    let schedule = Schedule::new(window)?;
    let moment = schedule.at(now);

    Ok(WindowStatus {
        open: moment.open.is_some(),
        changes_at: moment.open.map(|o| o.until).or(moment.next.map(|o| o.from)),
        openings: schedule.week(now),
    })
}

fn assignment_view(assignment: ProfileAssignment, now: Timestamp) -> DomainResult<AssignmentView> {
    let window_status = assignment.window.as_ref().map(|w| window_status(w, now)).transpose()?;

    Ok(AssignmentView { assignment, window_status })
}

/// The window of a request, checked. Setting approvals aside takes the right
/// to change the rules that ask for them.
async fn checked_window(caller: &Caller, scope: &EntityRef, w: Option<NewWindow>) -> ApiResult<Option<AccessWindow>> {
    let Some(w) = w else { return Ok(None) };
    let window = AccessWindow::try_from(w)?;
    let window = Schedule::new(&window)?.window().clone();

    if window.skip_approval && !missing(caller, &[Action::RemoteRules], scope).await.is_empty() {
        let why = "a window that skips approvals needs `remote.rules` on the scope";
        caller.audit_denied(forge_core::audit_actions::ACCESS_ASSIGN, scope, None, why).await;

        return Err(ApiError::forbidden(why));
    }

    Ok(Some(window))
}

/// `GET /access/assignments`: assignments at scopes where the caller has
/// `user.manage`, and the caller's own.
pub async fn list_assignments(
    State(state): State<AccessState>,
    caller: Caller,
) -> ApiResult<Json<Vec<AssignmentView>>> {
    let me = caller.session.user.id;
    let mine = state.policy.groups_of(me);
    let all = state.store.list_assignments().await?;
    let allowed = caller.can_many(Action::UserManage, all.iter().map(|a| a.scope.clone()).collect()).await;
    let now = state.clock.now();
    let out: DomainResult<Vec<_>> = all
        .into_iter()
        .zip(allowed)
        .filter(|(a, ok)| *ok || a.user_id == Some(me) || a.group_id.is_some_and(|g| mine.contains(&g)))
        .map(|(a, _)| assignment_view(a, now))
        .collect();

    Ok(Json(out?))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct NewAssignment {
    #[schemars(with = "Option<String>")]
    #[serde(default)]
    pub user_id: Option<UserId>,
    /// Username or email (alternative to `user_id`).
    #[serde(default)]
    pub login: Option<String>,
    /// A group instead of a user: every member gets the profile.
    #[schemars(with = "Option<String>")]
    #[serde(default)]
    pub group_id: Option<GroupId>,
    #[schemars(with = "String")]
    pub profile_id: PermissionProfileId,
    /// `<kind>:<id>`: workspace, cluster, project, environment, server or service.
    pub scope: String,
    /// Minutes until it stops granting (1 to 525 600); default: no expiry.
    #[serde(default)]
    pub expires_in_minutes: Option<u32>,
    /// The hours in which it grants anything; default: always.
    #[serde(default)]
    pub window: Option<NewWindow>,
}

/// `POST /access/assignments`.
pub async fn assign(
    State(state): State<AccessState>,
    caller: Caller,
    Json(req): Json<NewAssignment>,
) -> ApiResult<(StatusCode, Json<AssignmentView>)> {
    let scope = parse_scope(&req.scope)?;
    caller.authorize(Action::UserManage, scope.clone()).await?;
    caller.require_mfa(forge_core::audit_actions::ACCESS_ASSIGN, &scope).await?;

    // The scope must exist (fails closed for forged ids).
    state.resolver.resolve(&scope).await?;

    let (user_id, group_id) = match (req.group_id, req.user_id, req.login.as_deref()) {
        (Some(g), None, None) => {
            state.store.get_group(g).await?.ok_or_else(|| ApiError::not_found("no such group"))?;
            (None, Some(g))
        }
        (Some(_), _, _) => return Err(ApiError::bad_request("give a group_id or a user, not both")),
        (None, Some(id), _) => {
            (Some(state.store.get_user(id).await.map_err(|_| ApiError::not_found("no such user"))?.id), None)
        }
        (None, None, Some(login)) => match forge_identity::accounts::find_by_login(&state.store, login).await? {
            Some(u) => (Some(u.id), None),
            None => return Err(ApiError::not_found("no such user")),
        },
        _ => return Err(ApiError::bad_request("user_id, login or group_id required")),
    };

    // One assignment, publish or archive at a time: what is checked below
    // is what gets stored and linked.
    let _serial = state.access_lock.lock().await;
    let p = load(&state, req.profile_id).await?;
    if p.archived_at.is_some() {
        return Err(ApiError::conflict("the profile is archived"));
    }

    let actions = forge_identity::access::current_actions(state.deps(), &p).await?;
    let missing = missing(&caller, &actions, &scope).await;
    if !missing.is_empty() {
        caller
            .audit_denied(
                forge_core::audit_actions::ACCESS_ASSIGN,
                &scope,
                None,
                "the caller lacks actions of the profile at this scope",
            )
            .await;
        return Err(ApiError::new(
            StatusCode::FORBIDDEN,
            crate::error_codes::ESCALATION,
            format!("you can only hand out what you hold here; missing: {}", names(&missing).join(", ")),
        ));
    }

    let window = checked_window(&caller, &scope, req.window).await?;
    let now = state.clock.now();

    let expires_at = match req.expires_in_minutes {
        None => None,
        Some(m) if (1..=525_600).contains(&m) => Some(now.plus(std::time::Duration::from_secs(u64::from(m) * 60))),
        Some(_) => return Err(ApiError::bad_request("expires_in_minutes: 1 to 525600")),
    };

    let a = ProfileAssignment {
        id: ProfileAssignmentId::new(),
        user_id,
        group_id,
        profile_id: p.id,
        scope: scope.clone(),
        expires_at,
        window,
        created_by: caller.principal().to_string(),
        created_at: now,
    };
    forge_identity::access::assign(state.deps(), &a).await?;
    caller
        .audit(
            forge_core::audit_actions::ACCESS_ASSIGN,
            &scope,
            None,
            json!({ "assignment": a.id, "user": user_id, "group": group_id, "profile": p.id, "profile_name": p.name, "revision": p.revision, "expires_at": a.expires_at, "window": a.window }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(assignment_view(a, now)?)))
}

/// `DELETE /access/assignments/{id}`: never needs MFA.
pub async fn unassign(
    State(state): State<AccessState>,
    caller: Caller,
    Path(id): Path<ProfileAssignmentId>,
) -> ApiResult<StatusCode> {
    let a = state
        .store
        .list_assignments()
        .await?
        .into_iter()
        .find(|a| a.id == id)
        .ok_or_else(|| ApiError::not_found("assignment not found"))?;
    caller.authorize(Action::UserManage, a.scope.clone()).await?;
    let _serial = state.access_lock.lock().await;
    forge_identity::access::unassign(state.deps(), id).await?;
    caller
        .audit(
            forge_core::audit_actions::ACCESS_UNASSIGN,
            &a.scope,
            None,
            json!({ "assignment": id, "user": a.user_id, "group": a.group_id, "profile": a.profile_id }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}
