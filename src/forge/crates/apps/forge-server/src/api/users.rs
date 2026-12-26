//! Person accounts managed by an administrator, and a person's own
//! sessions.
//!
//! * `GET /api/v1/users`: every account with `disabled`, `last_active` and
//!   `kind` (`person` or `service`: a service account signs in with tokens).
//! * `PATCH /api/v1/users/{id}` `{ disabled?, display_name? }` and
//!   `DELETE /api/v1/users/{id}`: `user.manage` on the platform; disable
//!   and delete need an MFA-verified session. Never yourself, never the
//!   last enabled platform administrator. Disabling denies the account
//!   every action at once (D-284), ends its sessions, API keys, terminals
//!   and event streams, cancels its queued and running jobs and revokes the
//!   SFTP grants it owns.
//! * `GET /api/v1/me/sessions`, `DELETE /api/v1/me/sessions/{id}`: the
//!   caller's own sessions, by an id that is not the session token. Only a
//!   signed-in session may use them, not an API key or a connector token.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_core::audit_actions::{SESSION_REVOKE, USER_DELETE, USER_DISABLE, USER_ENABLE, USER_UPDATE};
use forge_core::model::User;
use forge_core::{Action, EntityKind, EntityRef, Principal, UserId};
use forge_identity::accounts::UserRow;
use forge_identity::session_activity::SessionView;
use serde::Serialize;

use crate::api::areas::{FilesState, TenancyState};
use crate::api::audit_value::audit_value;
use crate::auth::{Caller, SignIn};
use crate::error::{ApiError, ApiResult};

fn user_ref(id: UserId) -> EntityRef {
    EntityRef::new(EntityKind::User, id)
}

/// Audit details of a disable or enable.
#[derive(Serialize)]
struct LoginDetails<'a> {
    login: &'a str,
}

/// Audit details of a display name change.
#[derive(Serialize)]
struct ProfileDetails<'a> {
    display_name: &'a str,
}

/// Audit details of an account deletion.
#[derive(Serialize)]
struct DeleteDetails<'a> {
    login: &'a str,
    bindings_removed: usize,
}

/// Audit details of a disable.
#[derive(Serialize)]
struct DisableDetails<'a> {
    login: &'a str,
    #[serde(flatten)]
    ended: EndedWork,
}

/// What disabling or deleting an account ended besides its sign-ins, for
/// the audit log.
#[derive(Serialize)]
pub(super) struct EndedWork {
    jobs_cancelled: usize,
    grants_revoked: usize,
    /// Why cancelling the jobs failed, if it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    jobs_error: Option<String>,
    /// Why revoking the grants failed, if it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    grants_error: Option<String>,
}

/// Audit details of signing out one of your own sessions.
#[derive(Serialize)]
struct SessionDetails<'a> {
    session: &'a str,
    current: bool,
}

/// Every account, with when it was last active.
pub async fn list(State(state): State<TenancyState>, caller: Caller) -> ApiResult<Json<Vec<UserRow>>> {
    caller.authorize(Action::UserManage, EntityRef::platform()).await?;

    Ok(Json(state.accounts.list().await?))
}

/// Disables or enables an account and changes its display name.
pub async fn update(
    State(state): State<TenancyState>,
    State(files): State<FilesState>,
    caller: Caller,
    Path(id): Path<UserId>,
    Json(req): Json<forge_api_types::tenancy::UpdateUser>,
) -> ApiResult<Json<User>> {
    caller.authorize(Action::UserManage, EntityRef::platform()).await?;
    let user = state.accounts.get(id).await?;

    if req.disabled == Some(true) && !user.disabled {
        disable(&state, &files, &caller, &user).await?;
    } else if req.disabled == Some(false) && user.disabled {
        state.accounts.enable(id).await?;
        caller.audit(USER_ENABLE, &user_ref(id), None, audit_value(&LoginDetails { login: user.login() })).await;
    }

    if let Some(name) = req.display_name.as_deref() {
        let changed =
            state.identity.update_profile(&user, user.username.as_deref(), user.email.as_deref(), name).await?;
        let details = ProfileDetails { display_name: &changed.display_name };

        caller.audit(USER_UPDATE, &user_ref(id), None, audit_value(&details)).await;
    }

    Ok(Json(state.accounts.get(id).await?))
}

/// Disables `user`: refused for yourself and the last administrator, and
/// without an MFA-verified session. Sessions and API keys end with the flag
/// and the policy denies the account at once; open streams, queued and
/// running jobs and owned SFTP grants end here. A failure after the flag is
/// audited as a failed disable, so the change is never unrecorded.
async fn disable(state: &TenancyState, files: &FilesState, caller: &Caller, user: &User) -> ApiResult<()> {
    let id = user.id;
    guard(state, caller, USER_DISABLE, id).await?;
    caller.require_mfa(USER_DISABLE, &user_ref(id)).await?;

    if let Err(f) = state.accounts.disable(id).await {
        if f.disabled {
            end_streams(state, id);
        }

        let note = if f.disabled { "the account is disabled; ending its sessions or API keys failed: " } else { "" };
        let details = audit_value(&LoginDetails { login: user.login() });
        caller.audit_failed(USER_DISABLE, &user_ref(id), None, details, &format!("{note}{}", f.error)).await;

        return Err(f.error.into());
    }

    end_streams(state, id);

    let ended = end_work(state, files, caller, id).await;
    let details = DisableDetails { login: user.login(), ended };
    caller.audit(USER_DISABLE, &user_ref(id), None, audit_value(&details)).await;

    Ok(())
}

/// Cancels the queued and running jobs of a disabled or deleted account and
/// revokes the SFTP grants it owns; each is audited on its own. A failure
/// does not undo the change (the policy already refuses the jobs' steps and
/// the grants' use): the caller records it with the change.
pub(super) async fn end_work(state: &TenancyState, files: &FilesState, caller: &Caller, id: UserId) -> EndedWork {
    let me = Principal::User(id);
    let (jobs_cancelled, jobs_error) = match state.jobs.cancel_jobs_of(&me, &caller.principal().to_string()).await {
        Ok(ids) => (ids.len(), None),
        Err(e) => (0, Some(e.to_string())),
    };

    let admin = forge_files::Actor::user(caller.principal(), caller.ctx());
    let (grants_revoked, grants_error) = match files.files.revoke_grants_of(&me, &admin).await {
        Ok(n) => (n, None),
        Err(e) => (0, Some(e.to_string())),
    };

    EndedWork { jobs_cancelled, grants_revoked, jobs_error, grants_error }
}

/// Deletes a person account. The account's rows go in one transaction;
/// unlinking its role bindings from the in-memory policy follows, and a
/// failure there is logged (the account no longer exists to use them).
pub async fn delete(
    State(state): State<TenancyState>,
    caller: Caller,
    Path(id): Path<UserId>,
) -> ApiResult<StatusCode> {
    caller.authorize(Action::UserManage, EntityRef::platform()).await?;
    let user = state.accounts.get(id).await?;
    guard(&state, &caller, USER_DELETE, id).await?;
    caller.require_mfa(USER_DELETE, &user_ref(id)).await?;

    let bindings = state.accounts.delete(id).await?;
    state.forget_bindings(&bindings);
    end_streams(&state, id);

    let details = DeleteDetails { login: user.login(), bindings_removed: bindings.len() };
    caller.audit(USER_DELETE, &user_ref(id), None, audit_value(&details)).await;

    Ok(StatusCode::NO_CONTENT)
}

/// Refuses acting on yourself and on the last enabled platform
/// administrator, and audits the refusal.
pub(super) async fn guard(state: &TenancyState, caller: &Caller, action: &str, target: UserId) -> ApiResult<()> {
    let Principal::User(me) = caller.principal();

    if let Some(block) = state.accounts.removal_block(me, target).await? {
        caller.audit_denied(action, &user_ref(target), None, block.reason()).await;

        return Err(ApiError::conflict(block.reason()));
    }

    Ok(())
}

/// Ends a user's open terminals, exec sessions and event streams.
pub(super) fn end_streams(state: &TenancyState, id: UserId) {
    state.remote_sessions.end_matching(|_, u| u == id);

    // No receiver means no open stream to end.
    let _ = state.signed_out.send(id);
}

/// The stored hash of the caller's session, when it signed in with one.
fn current_session(caller: &Caller) -> Option<&str> {
    match caller.sign_in() {
        SignIn::Session(hash) => Some(hash.as_str()),
        SignIn::ApiKey(_) => None,
    }
}

/// Refuses callers that are not a full sign-in: an API key or service
/// account token, or an AI connector's token, must not list or end the
/// owner's sessions.
fn require_session(caller: &Caller) -> ApiResult<()> {
    if caller.via_api_key() || caller.session.connection.is_some() {
        return Err(ApiError::forbidden(
            "your sessions are listed and signed out from a signed-in session (console or `forge login`), not with an API key or a connector token",
        ));
    }

    Ok(())
}

/// The caller's own unexpired sessions (console and CLI sign-ins).
pub async fn my_sessions(State(state): State<TenancyState>, caller: Caller) -> ApiResult<Json<Vec<SessionView>>> {
    require_session(&caller)?;
    let Principal::User(me) = caller.principal();

    Ok(Json(state.session_activity.list(me, current_session(&caller)).await?))
}

/// Signs out one of the caller's own sessions.
pub async fn revoke_my_session(
    State(state): State<TenancyState>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    require_session(&caller)?;
    let Principal::User(me) = caller.principal();
    let revoked = state
        .session_activity
        .revoke(me, &id, current_session(&caller))
        .await?
        .ok_or_else(|| ApiError::not_found("session not found"))?;

    let sign_in = SignIn::Session(revoked.id_hash.clone());
    state.remote_sessions.end_matching(|s, _| *s == sign_in);
    let details = SessionDetails { session: &id, current: revoked.view.current };
    caller.audit(SESSION_REVOKE, &user_ref(me), None, audit_value(&details)).await;

    Ok(StatusCode::NO_CONTENT)
}
