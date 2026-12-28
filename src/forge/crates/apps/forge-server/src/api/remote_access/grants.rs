//! Login grants: list, create and delete.

use std::time::Duration;

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_api_types::remote_access::{LoginGrant as View, Named, NewLoginGrant};
use forge_core::login_grants::{Grantee, LoginGrant};
use forge_core::{Action, EntityRef, LoginGrantId, Timestamp, audit_actions};
use forge_remote_policy::Names;
use serde::Serialize;

use super::place;
use crate::api::areas::{Remote, RemoteState};
use crate::api::audit_value::audit_value;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// A year, in minutes.
const LONGEST: u32 = 525_600;

/// What the audit log says about a grant.
#[derive(Debug, Serialize)]
struct Audited<'a> {
    #[serde(flatten)]
    grant: &'a LoginGrant,
    grantee_name: String,
}

fn view(g: &LoginGrant, names: &Names, now: Timestamp) -> View {
    let (kind, id) = match g.grantee {
        Grantee::User(u) => ("user", u.to_string()),
        Grantee::Group(x) => ("group", x.to_string()),
    };

    View {
        id: g.id.to_string(),
        grantee: Named { kind: kind.into(), id, name: names.grantee(g.grantee) },
        scope: place(names, &g.scope),
        accounts: g.accounts.clone(),
        any_account: g.any_account,
        default_account: g.default_account.clone(),
        commands: g.commands.clone(),
        ssh_tunnel: g.ssh_tunnel,
        expires_at: g.expires_at.map(|t| t.0),
        expired: g.expired(now),
        created_by: g.created_by.clone(),
        created_at: g.created_at.0,
    }
}

/// `GET /remote-access/login-grants`: those at scopes where the caller has
/// `user.manage`, and the caller's own.
pub async fn list_grants(State(state): State<RemoteState>, caller: Caller) -> ApiResult<Json<Vec<View>>> {
    let grants = state.logins.repository().login_grants().await?;
    let mine: Vec<LoginGrantId> =
        state.logins.repository().login_grants_of(caller.session.user.id).await?.iter().map(|g| g.id).collect();
    let allowed = caller.can_many(Action::UserManage, grants.iter().map(|g| g.scope.clone()).collect()).await;
    let (names, now) = (state.directory.names().await?, state.clock.now());

    Ok(Json(
        grants
            .iter()
            .zip(allowed)
            .filter(|(g, ok)| *ok || mine.contains(&g.id))
            .map(|(g, _)| view(g, &names, now))
            .collect(),
    ))
}

fn clean(list: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();

    for x in list {
        let x = x.trim().to_owned();

        if !x.is_empty() && !out.contains(&x) {
            out.push(x);
        }
    }

    out
}

async fn grantee(state: &Remote, req: &NewLoginGrant) -> ApiResult<Grantee> {
    match (&req.user, &req.group) {
        (Some(u), None) => Ok(Grantee::User(state.directory.find_user(u).await?)),
        (None, Some(g)) => Ok(Grantee::Group(state.directory.find_group(g).await?)),
        _ => Err(ApiError::bad_request("give exactly one of `user` and `group`")),
    }
}

/// Audits a new grant; returns the names it looked up.
pub(super) async fn audit_created(state: &Remote, caller: &Caller, grant: &LoginGrant) -> ApiResult<Names> {
    let names = state.directory.names().await?;
    let audited = Audited { grant, grantee_name: names.grantee(grant.grantee) };
    caller.audit(audit_actions::REMOTE_LOGIN_GRANT_CREATE, &grant.scope, None, audit_value(&audited)).await;

    Ok(names)
}

/// `POST /remote-access/login-grants` (`remote.grant` on the scope, MFA).
pub async fn create_grant(
    State(state): State<RemoteState>,
    caller: Caller,
    Json(req): Json<forge_api_types::remote_access::NewLoginGrant>,
) -> ApiResult<(StatusCode, Json<View>)> {
    let scope: EntityRef = req.scope.parse().map_err(ApiError::bad_request)?;
    caller.authorize(Action::RemoteGrant, scope.clone()).await?;

    let now = state.clock.now();

    let expires_at = match req.expires_in_minutes {
        None => None,
        Some(m) if (1..=LONGEST).contains(&m) => Some(now.plus(Duration::from_secs(u64::from(m) * 60))),
        Some(_) => return Err(ApiError::bad_request(format!("expires_in_minutes: 1 to {LONGEST}"))),
    };

    let grant = LoginGrant {
        id: LoginGrantId::new(),
        grantee: grantee(&state, &req).await?,
        scope,
        accounts: clean(req.accounts),
        any_account: req.any_account,
        default_account: req.default_account.map(|d| d.trim().to_owned()).filter(|d| !d.is_empty()),
        commands: clean(req.commands),
        ssh_tunnel: req.ssh_tunnel,
        expires_at,
        created_by: caller.principal().to_string(),
        created_at: now,
    };
    grant.check()?;
    state.logins.repository().add_login_grant(&grant).await?;
    let names = audit_created(&state, &caller, &grant).await?;

    Ok((StatusCode::CREATED, Json(view(&grant, &names, now))))
}

/// `DELETE /remote-access/login-grants/{id}` (`user.manage` on the scope):
/// taking access away never needs MFA. Open sessions that need the grant end
/// at their next check.
pub async fn remove_grant(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<LoginGrantId>,
) -> ApiResult<StatusCode> {
    let not_found = || ApiError::not_found("login grant not found");
    let grant = state.logins.repository().get_login_grant(id).await?.ok_or_else(not_found)?;
    caller.authorize(Action::UserManage, grant.scope.clone()).await?;

    if !state.logins.repository().delete_login_grant(id).await? {
        return Err(not_found());
    }

    let grantee_name = state.directory.names().await?.grantee(grant.grantee);
    let audited = Audited { grant: &grant, grantee_name };
    caller.audit(audit_actions::REMOTE_LOGIN_GRANT_DELETE, &grant.scope, None, audit_value(&audited)).await;

    Ok(StatusCode::NO_CONTENT)
}
