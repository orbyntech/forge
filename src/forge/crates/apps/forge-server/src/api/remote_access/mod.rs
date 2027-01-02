//! Controlled access to nodes: who may use which account (D-333), and which
//! commands need a reason or an approval (D-336).

mod access;
mod break_glass;
mod direct_logins;
mod extensions;
mod grants;
mod policy;
mod recordings;
mod requests;
mod rules;

pub use access::{AccessQuery, access_report};
pub use break_glass::{BreakGlassQuery, list_break_glass, review_break_glass};
pub use direct_logins::{DirectLoginsQuery, direct_logins};
pub use extensions::request_extension;
pub use grants::{create_grant, list_grants, remove_grant};
pub use policy::{get_policy, set_policy};
pub use recordings::{get_recording_policy, recording, set_recording_policy};
pub use requests::{RequestsQuery, approve_request, cancel_request, deny_request, get_request, list_requests};
pub use rules::{
    add_example_rules, create_rule, get_approval_times, list_rules, remove_rule, set_approval_times, test_rules,
    update_rule,
};

use axum::Router;
use axum::routing::{delete, get, post, put};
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
        .route("/remote-access/direct-logins", get(direct_logins))
        .route("/remote-access/rules", get(list_rules).post(create_rule))
        .route("/remote-access/rules/examples", post(add_example_rules))
        .route("/remote-access/rules/test", post(test_rules))
        .route("/remote-access/rules/{id}", put(update_rule).delete(remove_rule))
        .route("/remote-access/approval-times", get(get_approval_times).put(set_approval_times))
        .route("/remote-access/recordings", get(get_recording_policy).put(set_recording_policy))
        .route("/command-log/sessions/{id}/recording", get(recording))
        .route("/remote-access/requests", get(list_requests))
        .route("/remote-access/requests/{id}", get(get_request))
        .route("/remote-access/requests/{id}/approve", post(approve_request))
        .route("/remote-access/requests/{id}/deny", post(deny_request))
        .route("/remote-access/requests/{id}/cancel", post(cancel_request))
        .route("/remote-access/extensions", post(request_extension))
        .route("/remote-access/break-glass", get(list_break_glass))
        .route("/remote-access/break-glass/{session}/review", post(review_break_glass))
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
