//! How long a tunnel may live.

use forge_core::*;

use crate::api::areas::Remote;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

/// The expiry asked for, within the configured maximum and the grant's
/// own expiry (`cap`). `never` needs `[tunnels] allow_never_expiry` and
/// `access.manage`; denials are audited as `audit_action`.
#[allow(clippy::too_many_arguments, reason = "debt: a parameter struct replaces this list (refactor plan C5, R5)")]
pub(crate) async fn expiry(
    state: &Remote,
    caller: &Caller,
    ws: WorkspaceId,
    audit_action: &str,
    resource: &EntityRef,
    minutes: Option<u32>,
    never: bool,
    cap: Option<Timestamp>,
) -> ApiResult<Timestamp> {
    let t = &state.tunnel_settings;
    let now = state.clock.now();

    let wanted = if never {
        if !t.allow_never_expiry {
            caller.audit_denied(audit_action, resource, Some(ws), "never-expiring tunnels are disabled").await;
            return Err(ApiError::forbidden(
                "tunnels that never expire are disabled; an administrator can enable `[tunnels] allow_never_expiry`",
            ));
        }

        caller.authorize(Action::AccessManage, EntityRef::workspace(ws)).await?;
        NEVER_EXPIRES
    } else {
        let m = i64::from(minutes.unwrap_or(t.default_lifetime_hours * 60));
        if m == 0 || m * 60_000 > t.max_lifetime_ms() {
            return Err(ApiError::bad_request(format!(
                "the lifetime must be between 1 minute and {} hours",
                t.max_lifetime_hours
            )));
        }

        Timestamp(now.0.saturating_add(m * 60_000))
    };

    Ok(cap.map_or(wanted, |c| wanted.min(c)))
}
