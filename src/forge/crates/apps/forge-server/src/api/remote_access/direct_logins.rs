//! Accounts that can log in to a node without Forge (D-338).

use axum::Json;
use axum::extract::{Query, State};
use forge_api_types::remote_access::{DirectLoginAccount, DirectLogins};
use forge_core::login_grants::DirectLogin;
use forge_core::{Action, EntityRef, ServerId};
use serde::Deserialize;

use super::place;
use crate::api::areas::RemoteState;
use crate::auth::Caller;
use crate::error::ApiResult;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DirectLoginsQuery {
    /// Only this node.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub server: Option<ServerId>,
}

fn account(a: DirectLogin) -> DirectLoginAccount {
    DirectLoginAccount { name: a.name, keys: a.keys, password: a.password }
}

/// `GET /remote-access/direct-logins`: for the nodes where the caller has
/// `user.manage`. What a node said when its facts were last collected.
pub async fn direct_logins(
    State(state): State<RemoteState>,
    caller: Caller,
    Query(q): Query<DirectLoginsQuery>,
) -> ApiResult<Json<Vec<DirectLogins>>> {
    let nodes = state.nodes.all().await?.into_iter().map(|s| s.id);
    let nodes: Vec<ServerId> = nodes.filter(|id| q.server.is_none_or(|s| s == *id)).collect();
    let refs = nodes.iter().map(|n| EntityRef::server(*n)).collect();
    let allowed = caller.can_many(Action::UserManage, refs).await;
    let nodes: Vec<ServerId> = nodes.into_iter().zip(allowed).filter(|(_, ok)| *ok).map(|(n, _)| n).collect();
    let found = state.logins.direct_logins(&nodes).await?;
    let names = state.directory.names().await?;
    let rows = nodes.iter().zip(found).map(|(n, accounts)| DirectLogins {
        node: place(&names, &EntityRef::server(*n)),
        accounts: accounts.map(|a| a.into_iter().map(account).collect()),
    });

    Ok(Json(rows.collect()))
}
