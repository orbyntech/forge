//! Controlled access to nodes: who may use which account (D-333).

mod access;
mod grants;
mod policy;

pub use access::{AccessQuery, access_report};
pub use grants::{create_grant, list_grants, remove_grant};
pub use policy::{get_policy, set_policy};

use axum::Router;
use axum::routing::{delete, get};
use forge_api_types::remote_access::Named;
use forge_core::login_grants::Grantee;
use forge_core::{Action, EntityRef, GroupId, ServerId};
use forge_remote_policy::Names;

use crate::api::areas::RemoteState;
use crate::auth::Caller;
use crate::error::ApiResult;
use crate::state::AppState;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/remote-access/login-grants", get(list_grants).post(create_grant))
        .route("/remote-access/login-grants/{id}", delete(remove_grant))
        .route("/remote-access/login-policy", get(get_policy).put(set_policy))
        .route("/remote-access/access", get(access_report))
}

/// Refuses to add somebody to a group whose login grants the caller could
/// not hand out: joining gives them all.
pub(crate) async fn may_hand_out_group(state: &RemoteState, caller: &Caller, group: GroupId) -> ApiResult<()> {
    for g in state.logins.repository().login_grants().await? {
        if g.grantee == Grantee::Group(group) {
            caller.authorize(Action::RemoteGrant, g.scope).await?;
        }
    }

    Ok(())
}

/// Lets the caller use the account they just made on a node.
pub(crate) async fn grant_created(
    state: &RemoteState,
    caller: &Caller,
    server: ServerId,
    account: &str,
) -> ApiResult<()> {
    let by = caller.principal().to_string();

    if let Some(grant) = state.logins.grant_created(caller.session.user.id, server, account, &by).await? {
        grants::audit_created(state, caller, &grant).await?;
    }

    Ok(())
}

fn place(names: &Names, r: &EntityRef) -> Named {
    Named { kind: r.kind.as_str().to_owned(), id: r.id.clone(), name: names.place(r) }
}
