//! Login grants where they take effect (D-333): opening a terminal, each
//! command, and tunnels to a node's SSH port.

use axum::http::StatusCode;
use forge_core::{Action, EntityRef, LoginGrantId};
use forge_remote_policy::Login;

use crate::api::areas::Remote;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// Whether the caller's login grants cover `login`; a refusal is audited as
/// a denied `action`. `None`: no grant does, and grants only report for now.
pub(crate) async fn granted(
    state: &Remote,
    caller: &Caller,
    login: &Login<'_>,
    action: Action,
) -> ApiResult<Option<LoginGrantId>> {
    match state.logins.check(login).await? {
        Ok(grant) => Ok(grant),
        Err(refused) => {
            let why = refused.to_string();
            caller.audit_denied(action.as_str(), &EntityRef::server(login.server), None, &why).await;

            Err(ApiError::new(StatusCode::FORBIDDEN, crate::error_codes::LOGIN_NOT_GRANTED, why))
        }
    }
}
