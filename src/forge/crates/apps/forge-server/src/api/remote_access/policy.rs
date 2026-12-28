//! Whether login grants are enforced, and what enforcement would refuse.

use axum::Json;
use axum::extract::State;
use forge_api_types::remote_access::{LoginFinding, LoginPolicy, Named};
use forge_core::login_grants::GrantMode;
use forge_core::{Action, EntityRef, audit_actions};
use serde::Serialize;

use super::place;
use crate::api::areas::{Remote, RemoteState};
use crate::api::audit_value::audit_value;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

const MOST_FINDINGS: u32 = 500;

async fn view(state: &Remote) -> ApiResult<LoginPolicy> {
    let names = state.directory.names().await?;
    let findings = state
        .logins
        .repository()
        .login_findings(MOST_FINDINGS)
        .await?
        .into_iter()
        .map(|f| LoginFinding {
            user: Named { kind: "user".into(), id: f.user_id.to_string(), name: names.user(f.user_id) },
            node: place(&names, &EntityRef::server(f.server_id)),
            account: f.account,
            reason: f.reason.as_str().to_owned(),
            count: f.count,
            first_at: f.first_at.0,
            last_at: f.last_at.0,
        })
        .collect();

    Ok(LoginPolicy { mode: state.logins.mode().await?.as_str().to_owned(), findings })
}

/// `GET /remote-access/login-policy` (`user.manage` on the workspace).
pub async fn get_policy(State(state): State<RemoteState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<LoginPolicy>> {
    caller.authorize(Action::UserManage, EntityRef::workspace(ws)).await?;

    Ok(Json(view(&state).await?))
}

#[derive(Debug, Serialize)]
struct Changed {
    from: GrantMode,
    to: GrantMode,
}

/// `PUT /remote-access/login-policy` (`remote.grant` on the workspace, MFA).
pub async fn set_policy(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::remote_access::SetLoginPolicy>,
) -> ApiResult<Json<LoginPolicy>> {
    let scope = EntityRef::workspace(ws);
    caller.authorize(Action::RemoteGrant, scope.clone()).await?;

    let to = match req.mode.as_str() {
        "report" => GrantMode::Report,
        "enforce" => GrantMode::Enforce,
        _ => return Err(ApiError::bad_request("mode: `report` or `enforce`")),
    };

    let from = state.logins.mode().await?;
    state.logins.set_mode(to).await?;
    caller.audit(audit_actions::REMOTE_LOGIN_POLICY_UPDATE, &scope, Some(ws), audit_value(&Changed { from, to })).await;

    Ok(Json(view(&state).await?))
}
