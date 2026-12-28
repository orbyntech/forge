//! Access profiles and their revisions.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_core::permissions::{
    PermissionProfile, PermissionRepository, ProfileAssignment, ProfileRevision, check_name, parse_actions,
};
use forge_core::{Action, DomainError, EntityRef, PermissionProfileId, Role, UserId};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{missing, names, profile_ref};
use crate::api::areas::{Access, AccessState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

async fn view(state: &Access, p: &PermissionProfile) -> ApiResult<Value> {
    let actions = forge_identity::access::current_actions(state.deps(), p).await?;
    let mut v = serde_json::to_value(p).map_err(DomainError::internal)?;
    v["actions"] = json!(names(&actions));

    Ok(v)
}

pub(super) async fn load(state: &Access, id: PermissionProfileId) -> ApiResult<PermissionProfile> {
    state.store.get_profile(id).await?.ok_or_else(|| ApiError::not_found("profile not found"))
}

/// `GET /access/catalog`.
pub async fn catalog(State(state): State<AccessState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    let mfa = crate::api::openapi::mfa_actions();
    let mut roles_of: std::collections::HashMap<&str, Vec<&str>> = std::collections::HashMap::new();

    for role in Role::ALL {
        for a in state.policy.role_actions(role).map_err(DomainError::internal)? {
            roles_of.entry(a.as_str()).or_default().push(role.as_str());
        }
    }

    let actions: Vec<Value> = Action::ALL
        .iter()
        .map(|a| {
            let info = a.info();
            json!({
                "action": a.as_str(),
                "area": info.area,
                "label": info.label,
                "description": info.description,
                "level": info.level,
                "mfa": mfa.contains(a.as_str()),
                "roles": roles_of.get(a.as_str()).cloned().unwrap_or_default(),
            })
        })
        .collect();
    let scopes: Vec<&str> = forge_core::permissions::ASSIGNABLE_SCOPES.iter().map(|k| k.as_str()).collect();

    Ok(Json(json!({ "actions": actions, "scopes": scopes })))
}

/// `GET /access/profiles`.
pub async fn list(State(state): State<AccessState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<Vec<Value>>> {
    caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    let mut out = Vec::new();

    for p in state.store.list_profiles().await? {
        out.push(view(&state, &p).await?);
    }

    Ok(Json(out))
}

/// `GET /access/profiles/{id}`: the profile and every revision.
pub async fn get(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<PermissionProfileId>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::workspace(ws)).await?;
    let p = load(&state, id).await?;
    let mut v = view(&state, &p).await?;
    let revs: Vec<Value> = state
        .store
        .list_revisions(id)
        .await?
        .iter()
        .map(|r| json!({ "revision": r.revision, "actions": names(&r.actions), "created_by": r.created_by, "created_at": r.created_at }))
        .collect();
    v["revisions"] = json!(revs);

    Ok(Json(v))
}

pub(super) fn check_description(d: &str) -> ApiResult<String> {
    let d = d.trim();
    if d.chars().count() > forge_core::permissions::MAX_DESCRIPTION || d.chars().any(|c| c.is_control() && c != '\n') {
        return Err(ApiError::bad_request("description: at most 500 characters"));
    }

    Ok(d.to_owned())
}

async fn create_profile(
    state: &Access,
    caller: &Caller,
    name: &str,
    description: &str,
    actions: Vec<Action>,
    copied_from: Option<(PermissionProfileId, u32)>,
) -> ApiResult<PermissionProfile> {
    let now = state.clock.now();
    let id = PermissionProfileId::new();
    let by = caller.principal().to_string();
    let p = PermissionProfile {
        id,
        name: check_name(name)?,
        description: check_description(description)?,
        builtin: false,
        revision: 1,
        archived_at: None,
        created_by: by.clone(),
        created_at: now,
        updated_at: now,
    };
    let rev = ProfileRevision { profile_id: id, revision: 1, actions, created_by: by, created_at: now };
    let taken = |name: &str| ApiError::conflict(format!("a profile named `{name}` exists"));

    if state.store.list_profiles().await?.iter().any(|x| x.name.eq_ignore_ascii_case(&p.name)) {
        return Err(taken(&p.name));
    }

    match state.store.create_profile(&p, &rev).await {
        Err(DomainError::Conflict(_)) => return Err(taken(&p.name)),
        r => r?,
    }

    caller
        .audit(
            forge_core::audit_actions::ACCESS_PROFILE_CREATE,
            &profile_ref(id),
            None,
            json!({ "name": p.name, "revision": 1, "actions": names(&rev.actions), "copied_from": copied_from.map(|(i, r)| json!({ "profile": i, "revision": r })) }),
        )
        .await;

    Ok(p)
}

/// `POST /access/profiles`.
pub async fn create(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::access::NewProfile>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
    let actions = parse_actions(&req.actions)?;
    let p = create_profile(&state, &caller, &req.name, &req.description, actions, None).await?;

    Ok((StatusCode::CREATED, Json(view(&state, &p).await?)))
}

/// `POST /access/profiles/{id}/duplicate`.
pub async fn duplicate(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<PermissionProfileId>,
    Json(req): Json<forge_api_types::access::Duplicate>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
    let src = load(&state, id).await?;
    let actions = forge_identity::access::current_actions(state.deps(), &src).await?;
    let p = create_profile(&state, &caller, &req.name, &src.description, actions, Some((src.id, src.revision))).await?;

    Ok((StatusCode::CREATED, Json(view(&state, &p).await?)))
}

#[derive(Debug, Default, Deserialize, schemars::JsonSchema)]
pub struct DryRun {
    #[serde(default)]
    pub dry_run: bool,
}

/// `PUT /access/profiles/{id}`: publishes a new revision. Every assignment
/// moves to it, so the caller needs every new action at every assigned
/// scope. `?dry_run=true` returns the impact without publishing.
pub async fn publish(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<PermissionProfileId>,
    Query(q): Query<DryRun>,
    Json(req): Json<forge_api_types::access::Publish>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;

    if !q.dry_run {
        caller.require_mfa(forge_core::audit_actions::ACCESS_PROFILE_PUBLISH, &profile_ref(id)).await?;
    }

    let _serial = state.access_lock.lock().await;
    let p = load(&state, id).await?;
    if p.builtin {
        caller
            .audit_denied(
                forge_core::audit_actions::ACCESS_PROFILE_PUBLISH,
                &profile_ref(id),
                None,
                "built-in profiles are read-only",
            )
            .await;
        return Err(ApiError::conflict("built-in profiles are read-only; duplicate it to change it"));
    }

    if p.archived_at.is_some() {
        caller
            .audit_denied(
                forge_core::audit_actions::ACCESS_PROFILE_PUBLISH,
                &profile_ref(id),
                None,
                "the profile is archived",
            )
            .await;
        return Err(ApiError::conflict("the profile is archived"));
    }

    if req.expected_revision != p.revision {
        return Err(ApiError::conflict(format!("the profile is at revision {} now", p.revision)));
    }

    let before = forge_identity::access::current_actions(state.deps(), &p).await?;
    let after = parse_actions(&req.actions)?;
    let added: Vec<Action> = after.iter().copied().filter(|a| !before.contains(a)).collect();
    let removed: Vec<Action> = before.iter().copied().filter(|a| !after.contains(a)).collect();
    let now = state.clock.now();
    let assignments: Vec<ProfileAssignment> =
        state.store.list_assignments().await?.into_iter().filter(|a| a.profile_id == id && !a.expired(now)).collect();

    // Only what the revision adds can widen anyone's access.
    let mut blocked = Vec::new();

    for a in &assignments {
        let missing = missing(&caller, &added, &a.scope).await;
        if !missing.is_empty() {
            blocked.push(json!({ "assignment": a.id, "scope": a.scope.to_string(), "missing": names(&missing) }));
        }
    }

    let memberships = state.store.list_memberships().await?;
    let users: std::collections::BTreeSet<UserId> =
        assignments.iter().flat_map(|a| forge_identity::access::reached_users(a, &memberships)).collect();
    let impact = json!({
        "profile": id,
        "from_revision": p.revision,
        "added": names(&added),
        "removed": names(&removed),
        "assignments": assignments.len(),
        "users": users.len(),
        "blocked": blocked,
    });

    if q.dry_run {
        return Ok(Json(impact));
    }

    if !blocked.is_empty() {
        caller
            .audit_denied(
                forge_core::audit_actions::ACCESS_PROFILE_PUBLISH,
                &profile_ref(id),
                None,
                "the caller lacks added actions at assigned scopes",
            )
            .await;
        return Err(ApiError::new(
            StatusCode::CONFLICT,
            crate::error_codes::ESCALATION,
            format!("you would grant actions you don't hold at {} assigned scope(s); see ?dry_run=true", blocked.len()),
        ));
    }

    let rev = forge_identity::access::publish(state.deps(), &p, after, &caller.principal()).await?;
    caller
        .audit(
            forge_core::audit_actions::ACCESS_PROFILE_PUBLISH,
            &profile_ref(id),
            None,
            json!({ "name": p.name, "revision": rev.revision, "added": names(&added), "removed": names(&removed), "assignments": assignments.len() }),
        )
        .await;

    Ok(Json(view(&state, &load(&state, id).await?).await?))
}

/// `DELETE /access/profiles/{id}`: archives; its assignments stop granting
/// at once and it takes no new ones.
pub async fn archive(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
    Path(id): Path<PermissionProfileId>,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
    let _serial = state.access_lock.lock().await;
    let p = load(&state, id).await?;
    if p.builtin {
        caller
            .audit_denied(
                forge_core::audit_actions::ACCESS_PROFILE_ARCHIVE,
                &profile_ref(id),
                None,
                "built-in profiles are read-only",
            )
            .await;
        return Err(ApiError::conflict("built-in profiles cannot be archived"));
    }

    let n = forge_identity::access::archive(state.deps(), &p).await?;
    caller
        .audit(
            forge_core::audit_actions::ACCESS_PROFILE_ARCHIVE,
            &profile_ref(id),
            None,
            json!({ "name": p.name, "assignments_unlinked": n }),
        )
        .await;

    Ok(Json(json!({ "archived": id, "assignments_unlinked": n })))
}
