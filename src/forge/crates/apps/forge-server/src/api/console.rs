//! `GET /me/capabilities`: which console areas the signed-in caller may
//! open, so the navigation hides what the server would refuse.

use axum::Json;
use axum::extract::State;
use serde::Serialize;

use crate::api::areas::AccessState;
use crate::auth::{Caller, Ws};
use crate::error::ApiResult;
use forge_identity::console_access::{ConsoleAccess, ConsoleCapabilities};

/// One boolean per gated navigation entry.
#[derive(Debug, Serialize, schemars::JsonSchema)]
pub struct MyCapabilities {
    #[serde(flatten)]
    pub capabilities: ConsoleCapabilities,
}

/// The caller's navigation capabilities. Hints for the console only: every
/// endpoint still authorizes its own requests.
pub async fn capabilities(
    State(state): State<AccessState>,
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<MyCapabilities>> {
    let store = &state.store;
    let access = ConsoleAccess {
        bindings: store,
        permissions: store,
        policy: state.policy.as_ref(),
        authz: state.authz.as_ref(),
        servers: store,
        connectors: store,
        approvals: store,
        requests: store,
    };
    let capabilities = access.for_user(caller.session.user.id, ws, state.clock.now()).await?;

    Ok(Json(MyCapabilities { capabilities }))
}
