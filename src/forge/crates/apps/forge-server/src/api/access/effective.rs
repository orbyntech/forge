//! What somebody may do at one place, and why.

use axum::Json;
use axum::extract::{Query, State};
use forge_core::access_windows::AccessWindow;
use forge_core::permissions::{PermissionRepository, parse_scope};
use forge_core::{Action, EntityRef, GroupId, PermissionProfileId, Principal, ProfileAssignmentId, Timestamp, UserId};
use serde::Deserialize;

use super::assignments::window_status;
use crate::api::areas::AccessState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct EffectiveQuery {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub user_id: Option<UserId>,
    /// Username or email (alternative to `user_id`).
    #[serde(default)]
    pub login: Option<String>,
    /// `<kind>:<id>` from the assignable scopes.
    pub scope: String,
    /// The access at this time (epoch ms), with the windows that are open
    /// then; default: now.
    #[serde(default)]
    pub at: Option<i64>,
}

#[derive(Debug, serde::Serialize)]
pub struct EffectiveAction {
    pub action: Action,
    pub allowed: bool,
}

#[derive(Debug, serde::Serialize)]
pub struct EffectiveSource {
    pub assignment_id: ProfileAssignmentId,
    pub profile_id: PermissionProfileId,
    pub profile_name: String,
    pub scope: EntityRef,
    /// `direct` or `group`.
    pub via: &'static str,
    pub group_id: Option<GroupId>,
    pub group_name: Option<String>,
    /// Whether it grants anything at the time asked about.
    pub open: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<AccessWindow>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<Timestamp>,
}

#[derive(Debug, serde::Serialize)]
pub struct Effective {
    pub user_id: UserId,
    pub scope: EntityRef,
    /// The time the answer is for (epoch ms).
    pub at: Timestamp,
    pub actions: Vec<EffectiveAction>,
    pub sources: Vec<EffectiveSource>,
}

/// `GET /access/effective`: which actions `user_id` holds over `scope` and
/// everything beneath it, judged by the same policies as real requests (as
/// if signed in with MFA, so step-up is not shown as a denial), and the
/// assignments that reach it. Needs `user.manage` on the scope, or asking
/// about oneself. The user is named by id or by login; an unknown login
/// answers `404` only after that check, so it reveals nothing.
pub async fn effective(
    State(state): State<AccessState>,
    caller: Caller,
    Query(q): Query<EffectiveQuery>,
) -> ApiResult<Json<Effective>> {
    let scope = parse_scope(&q.scope)?;
    let target = forge_identity::accounts::named_user(&state.store, q.user_id, q.login.as_deref()).await?;
    if target != Some(caller.session.user.id) {
        caller.authorize(Action::UserManage, scope.clone()).await?;
    }

    let user_id = target.ok_or_else(|| ApiError::not_found("no such user"))?;
    let resolved = state.resolver.resolve(&scope).await?;
    let at = q.at.map_or_else(|| state.clock.now(), Timestamp);
    let allowed = state.authz.holds_over_at(Principal::User(user_id), &Action::ALL, &scope, at).await?;
    let actions = Action::ALL.iter().zip(allowed).map(|(a, ok)| EffectiveAction { action: *a, allowed: ok }).collect();

    // Assignments whose scope is the target or one of its ancestors.
    let groups = state.policy.groups_of(user_id);
    let group_names: std::collections::HashMap<GroupId, String> =
        state.store.list_groups().await?.into_iter().map(|g| (g.id, g.name)).collect();
    let mut sources = Vec::new();

    for a in state.store.list_assignments().await? {
        if a.expired(at) || !resolved.is_within(&a.scope) {
            continue;
        }

        let via = match (a.user_id, a.group_id) {
            (Some(u), _) if u == user_id => "direct",
            (_, Some(g)) if groups.contains(&g) => "group",
            _ => continue,
        };

        let Some(p) = state.store.get_profile(a.profile_id).await? else { continue };
        if p.archived_at.is_some() {
            continue;
        }

        let open = match &a.window {
            Some(w) => window_status(w, at)?.open,
            None => true,
        };

        sources.push(EffectiveSource {
            assignment_id: a.id,
            profile_id: p.id,
            profile_name: p.name,
            scope: a.scope,
            via,
            group_id: a.group_id,
            group_name: a.group_id.and_then(|g| group_names.get(&g).cloned()),
            open,
            window: a.window,
            expires_at: a.expires_at,
        });
    }

    Ok(Json(Effective { user_id, scope, at, actions, sources }))
}
