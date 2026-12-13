//! Revoking the grants of an owner who lost their account (disabled or
//! deleted, D-284). The grants already stop working, because every use is
//! authorized as the owner and an inactive principal is denied; revoking
//! them also closes open sessions at once and shows why in the list.

use forge_core::Principal;
use forge_core::model::AuditOutcome;
use serde::Serialize;

use crate::{Actor, FileError, FileResult, FileService};

/// Audit details of one revocation.
#[derive(Serialize)]
struct Revoked<'a> {
    grant: &'a str,
    reason: &'static str,
}

impl FileService {
    /// Revokes every unrevoked grant owned by `owner`, as `actor` (the
    /// administrator who disabled the account), and closes their open
    /// sessions. Each revocation is audited. Returns how many were revoked;
    /// without the grants feature, none. Safe to repeat.
    pub async fn revoke_grants_of(&self, owner: &Principal, actor: &Actor) -> FileResult<usize> {
        let Some(repo) = self.grants.clone() else { return Ok(0) };
        let owner = owner.to_string();
        let now = self.clock.now();
        let all = repo.list_all_grants().await.map_err(|e| FileError::Internal(e.to_string()))?;
        let mut revoked = 0;

        for mut g in all.into_iter().filter(|g| g.owner == owner && g.revoked_at.is_none()) {
            g.revoked_at = Some(now);
            repo.put_grant(&g).await.map_err(|e| FileError::Internal(e.to_string()))?;
            revoked += 1;

            // The grant is revoked even when its server is gone; only the
            // audit entry needs the server.
            match self.servers.get_server(g.server_id).await {
                Ok(server) => {
                    let why = Revoked { grant: &g.id, reason: "the owner's account was disabled or deleted" };

                    // Two strings always serialise; `Null` only keeps the type.
                    let details = serde_json::to_value(why).unwrap_or(serde_json::Value::Null);
                    self.record(
                        actor,
                        forge_core::audit_actions::FILE_GRANT_REVOKE,
                        &server,
                        AuditOutcome::Success,
                        details,
                    )
                    .await;
                }
                Err(e) => {
                    tracing::warn!(grant = %g.id, error = %e, "grant revoked; its server is gone, no audit entry")
                }
            }

            // No receiver means no open session to close.
            let _ = self.grant_drops.send(g.id.clone());
        }

        Ok(revoked)
    }
}
