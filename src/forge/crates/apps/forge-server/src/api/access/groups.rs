//! Groups and their members.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::permissions::{Group, GroupView, PermissionRepository, check_name};
use forge_core::ports::UserRepository;
use forge_core::{Action, DomainError, EntityRef, GroupId, UserId};
use serde::Deserialize;
use serde_json::json;

use super::profiles::check_description;
use super::{group_ref, missing, names};
use crate::api::areas::{Access, AccessState, RemoteState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

async fn load_group(state: &Access, id: GroupId) -> ApiResult<Group> {
    state.store.get_group(id).await?.ok_or_else(|| ApiError::not_found("group not found"))
}

fn group_view(g: Group, memberships: &[(GroupId, UserId)]) -> GroupView {
    let members = memberships.iter().filter(|(x, _)| *x == g.id).map(|(_, u)| *u).collect();
    GroupView { group: g, members }
}

/// `GET /access/groups`: every group with its members.
pub async fn list_groups(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<Vec<GroupView>>> {
    caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    let memberships = state.store.list_memberships().await?;

    Ok(Json(state.store.list_groups().await?.into_iter().map(|g| group_view(g, &memberships)).collect()))
}

/// `POST /access/groups` (`access.manage`). A new group has no members and
/// grants nothing.
pub async fn create_group(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::access::NewGroup>,
) -> ApiResult<(StatusCode, Json<GroupView>)> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
    let g = Group {
        id: GroupId::new(),
        name: check_name(&req.name)?,
        description: check_description(&req.description)?,
        created_by: caller.principal().to_string(),
        created_at: state.clock.now(),
    };

    match state.store.create_group(&g).await {
        Err(DomainError::Conflict(_)) => return Err(ApiError::conflict(format!("a group named `{}` exists", g.name))),
        r => r?,
    }

    caller
        .audit(forge_core::audit_actions::ACCESS_GROUP_CREATE, &group_ref(g.id), None, json!({ "name": g.name }))
        .await;

    Ok((StatusCode::CREATED, Json(GroupView { group: g, members: vec![] })))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct GroupPatch {
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
}

/// `PATCH /access/groups/{id}`: name and description only.
pub async fn update_group(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<GroupId>,
    Json(req): Json<GroupPatch>,
) -> ApiResult<Json<GroupView>> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
    let mut g = load_group(&state, id).await?;

    if let Some(n) = req.name.as_deref() {
        g.name = check_name(n)?;
    }

    if let Some(d) = req.description.as_deref() {
        g.description = check_description(d)?;
    }

    match state.store.update_group(&g).await {
        Err(DomainError::Conflict(_)) => return Err(ApiError::conflict(format!("a group named `{}` exists", g.name))),
        r => r?,
    }

    caller.audit(forge_core::audit_actions::ACCESS_GROUP_UPDATE, &group_ref(id), None, json!({ "name": g.name })).await;
    let memberships = state.store.list_memberships().await?;

    Ok(Json(group_view(g, &memberships)))
}

/// `DELETE /access/groups/{id}`: the group, its memberships and its
/// assignments; every grant through it ends at once. Refused while a rule
/// for commands asks the group for approvals: nobody could give them.
pub async fn delete_group(
    State(state): State<AccessState>,
    State(remote): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<GroupId>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
    let g = load_group(&state, id).await?;
    let asking = remote.rules.asking(id).await?;

    if !asking.is_empty() {
        return Err(ApiError::conflict(format!(
            "rules for commands on nodes ask this group for approvals: {}. Change them first",
            asking.join(", ")
        )));
    }

    let _serial = state.access_lock.lock().await;
    let n = forge_identity::access::delete_group(state.deps(), id).await?;
    caller
        .audit(
            forge_core::audit_actions::ACCESS_GROUP_DELETE,
            &group_ref(id),
            None,
            json!({ "name": g.name, "assignments_removed": n }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

/// `PUT /access/groups/{id}/members/{user_id}`: needs `user.manage` on the
/// workspace, an MFA-verified session, and every action the group holds at
/// every scope it is assigned (the escalation guard), `remote.grant`
/// included where the group has login grants.
pub async fn add_member(
    State(state): State<AccessState>,
    State(remote): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Path((id, user_id)): Path<(GroupId, UserId)>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::UserManage, EntityRef::workspace(ws)).await?;
    caller.require_mfa(forge_core::audit_actions::ACCESS_GROUP_MEMBER_ADD, &group_ref(id)).await?;
    let g = load_group(&state, id).await?;
    let user = state.store.get_user(user_id).await.map_err(|_| ApiError::not_found("no such user"))?;
    let _serial = state.access_lock.lock().await;
    let now = state.clock.now();

    for a in state.store.list_assignments().await?.into_iter().filter(|a| a.group_id == Some(id) && !a.expired(now)) {
        let Some(p) = state.store.get_profile(a.profile_id).await? else { continue };
        if p.archived_at.is_some() {
            continue;
        }

        let actions = forge_identity::access::current_actions(state.deps(), &p).await?;
        let missing = missing(&caller, &actions, &a.scope).await;
        if !missing.is_empty() {
            caller
                .audit_denied(
                    forge_core::audit_actions::ACCESS_GROUP_MEMBER_ADD,
                    &group_ref(id),
                    None,
                    "the caller lacks actions the group holds at an assigned scope",
                )
                .await;
            return Err(ApiError::new(
                StatusCode::FORBIDDEN,
                crate::error_codes::ESCALATION,
                format!("the group holds actions you don't at {}; missing: {}", a.scope, names(&missing).join(", ")),
            ));
        }
    }

    crate::api::remote_access::may_hand_out_group(&remote, &caller, id).await?;
    let added = forge_identity::access::add_member(state.deps(), id, user.id).await?;
    if added {
        caller
            .audit(
                forge_core::audit_actions::ACCESS_GROUP_MEMBER_ADD,
                &group_ref(id),
                None,
                json!({ "group": g.name, "user": user.id }),
            )
            .await;
    }

    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /access/groups/{id}/members/{user_id}`: never needs MFA; the
/// user's grants through the group end at once.
pub async fn remove_member(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Path((id, user_id)): Path<(GroupId, UserId)>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::UserManage, EntityRef::workspace(ws)).await?;
    let g = load_group(&state, id).await?;
    let _serial = state.access_lock.lock().await;

    if forge_identity::access::remove_member(state.deps(), id, user_id).await? {
        caller
            .audit(
                forge_core::audit_actions::ACCESS_GROUP_MEMBER_REMOVE,
                &group_ref(id),
                None,
                json!({ "group": g.name, "user": user_id }),
            )
            .await;
    }

    Ok(StatusCode::NO_CONTENT)
}
