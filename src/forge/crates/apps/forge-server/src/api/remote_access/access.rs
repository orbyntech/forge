//! Where a person may connect, and as whom.

use axum::Json;
use axum::extract::{Query, State};
use forge_api_types::remote_access::{AccessReport, Named, NodeAccess};
use forge_core::access_windows::AccessTimes;
use forge_core::login_grants::GrantMode;
use forge_core::{AccessRequest, Action, AuthzContext, EntityRef, Principal, ServerId, UserId};
use serde::Deserialize;

use super::place;
use crate::api::areas::RemoteState;
use crate::auth::{Caller, Ws};
use crate::error::ApiResult;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AccessQuery {
    /// Somebody else, by id, user name or e-mail (`user.manage` on the
    /// workspace); default: you.
    #[serde(default)]
    pub user: Option<String>,
    /// Only this node.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub server: Option<ServerId>,
}

/// The nodes that are open, or will be when a window opens, with when the
/// access begins and ends.
async fn with_times(
    state: &RemoteState,
    user: UserId,
    nodes: Vec<(ServerId, bool)>,
) -> ApiResult<(Vec<ServerId>, Vec<AccessTimes>)> {
    let mut out = (Vec::new(), Vec::new());

    for (node, open) in nodes {
        let mfa = AuthzContext { mfa: true };
        let ask = AccessRequest::new(Principal::User(user), Action::TerminalOpen, EntityRef::server(node), mfa);
        let times = state.authz.access_times(&ask).await?;

        if open || !times.closed.is_empty() {
            out.0.push(node);
            out.1.push(times);
        }
    }

    Ok(out)
}

/// `GET /remote-access/access`: the nodes the person has `terminal.open` on,
/// and the accounts their login grants give there. A verified second factor
/// is assumed: connecting asks for it.
pub async fn access_report(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Query(q): Query<AccessQuery>,
) -> ApiResult<Json<AccessReport>> {
    let me = caller.session.user.id;

    let user = match q.user {
        None => me,
        Some(u) if u == me.to_string() => me,
        Some(u) => {
            caller.authorize(Action::UserManage, EntityRef::workspace(ws)).await?;
            state.directory.find_user(&u).await?
        }
    };

    let nodes: Vec<ServerId> =
        state.nodes.all().await?.into_iter().map(|s| s.id).filter(|id| q.server.is_none_or(|s| s == *id)).collect();
    let refs: Vec<EntityRef> = nodes.iter().map(|n| EntityRef::server(*n)).collect();

    let open = if user == me {
        caller.can_many_once_verified(Action::TerminalOpen, refs).await
    } else {
        let mfa = AuthzContext { mfa: true };
        let ask = |r| AccessRequest::new(Principal::User(user), Action::TerminalOpen, r, mfa);

        state.authz.is_allowed_many(&refs.into_iter().map(ask).collect::<Vec<_>>()).await
    };

    let (nodes, times) = with_times(&state, user, nodes.into_iter().zip(open).collect()).await?;
    let access = state.logins.access(user, &nodes).await?;
    let names = state.directory.names().await?;
    let nodes = nodes
        .iter()
        .zip(access)
        .zip(times)
        .map(|((n, a), t)| NodeAccess {
            node: place(&names, &EntityRef::server(*n)),
            accounts: a.accounts,
            default_account: a.default_account,
            commands: a.commands,
            shell: a.shell,
            ssh_tunnel: a.ssh_tunnel,
            ends_at: t.ends().map(|e| e.ends_at.0),
            closed: t.closed.into_iter().next().filter(|_| !t.standing && t.open.is_empty()).map(|c| c.text),
        })
        .collect();

    Ok(Json(AccessReport {
        user: Named { kind: "user".into(), id: user.to_string(), name: names.user(user) },
        enforced: state.logins.mode().await? == GrantMode::Enforce,
        nodes,
    }))
}
