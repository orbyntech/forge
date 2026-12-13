//! Signing in with a grant and checking it while it is used.

use std::net::IpAddr;

use forge_core::files::{FileGrant, NODE_ROOT};
use forge_core::model::AuditOutcome;
use forge_core::{Action, Principal};
use forge_secrets::crypto::{constant_time_eq, sha256_hex};

use crate::{Actor, FileError, FileResult, FileService};

use super::*;

impl FileService {
    /// Checks an SFTP login. Every failure gives the same answer.
    pub async fn authenticate(&self, user: &str, token: &str, peer: Option<IpAddr>) -> FileResult<Actor> {
        let generic = || FileError::Denied("invalid credentials".into());
        let repo = self.grants_repo()?.clone();

        if !(user.len() == 18 && user.starts_with("fg") && user[2..].bytes().all(|b| b.is_ascii_hexdigit())) {
            return Err(generic());
        }

        let g = repo.get_grant(user).await.map_err(|e| FileError::Internal(e.to_string()))?.ok_or_else(generic)?;
        let hash = sha256_hex(token.as_bytes());
        if !constant_time_eq(hash.as_bytes(), g.token_hash.as_bytes()) {
            return Err(generic());
        }

        if !g.is_active(self.clock.now()) || !ip_allowed(&g.allowed_ips, peer) {
            return Err(generic());
        }

        let creator: Principal = g.owner.parse().map_err(|_| generic())?;
        let server = g.server_id;
        let actor = Actor::Grant { grant: Box::new(g), creator };

        // The owner must still hold `file.read` there: a disabled or deleted
        // owner (D-284) or a lost role refuses the login itself.
        if !self.can(&actor, Action::FileRead, server).await {
            return Err(generic());
        }

        Ok(actor)
    }

    /// The grant behind an actor, re-read now (active or an error).
    pub async fn current_grant(&self, actor: &Actor) -> FileResult<Option<FileGrant>> {
        let Actor::Grant { grant, .. } = actor else { return Ok(None) };
        let repo = self.grants_repo()?.clone();
        let g = repo
            .get_grant(&grant.id)
            .await
            .map_err(|e| FileError::Internal(e.to_string()))?
            .filter(|g| g.is_active(self.clock.now()))
            .ok_or_else(|| FileError::Denied("this access has expired or was revoked".into()))?;

        Ok(Some(g))
    }

    /// Checks a grant actor against one operation: root, operations and
    /// transfer allowance. Runs before the creator's own Cedar checks.
    pub(crate) async fn check_grant(&self, actor: &Actor, root_id: &str, actions: &[Action]) -> FileResult<()> {
        let Some(g) = self.current_grant(actor).await? else { return Ok(()) };
        if !g.roots.iter().any(|r| r == root_id) {
            return Err(FileError::Denied("this access does not cover that folder".into()));
        }

        for a in actions {
            let ok = match a {
                Action::FileRead | Action::FileNode => true,
                Action::FileWrite => g.write,
                Action::FileDelete => g.delete,
                _ => false,
            };

            if !ok {
                return Err(FileError::Denied(format!("this access does not allow `{a}`")));
            }
        }

        if root_id == NODE_ROOT && !g.roots.iter().any(|r| r == NODE_ROOT) {
            return Err(FileError::Denied("this access does not cover the whole node".into()));
        }

        if g.transfer_limit.is_some_and(|l| g.bytes_transferred >= l) {
            return Err(FileError::TooLarge("this access has used up its transfer allowance".into()));
        }

        // The owner must hold every right this operation uses right now, on
        // this node (read, upload/create, delete/replace). Checked against the
        // grant as stored, so an ownership change applies at once.
        let owner: Principal =
            g.owner.parse().map_err(|_| FileError::Denied("this access has no valid owner".into()))?;
        let as_owner = Actor::Grant { grant: Box::new(g.clone()), creator: owner };

        for a in actions {
            if !self.can(&as_owner, *a, g.server_id).await {
                return Err(FileError::Denied(format!("the owner of this access no longer holds `{a}` on this node")));
            }
        }

        Ok(())
    }

    /// Whether a grant may still be used: not revoked or expired, and its
    /// creator still holds `file.read` on the server (losing the role ends it).
    pub async fn grant_is_active(&self, id: &str) -> bool {
        let Some(repo) = self.grants.as_ref() else { return false };
        let Ok(Some(g)) = repo.get_grant(id).await else { return false };
        if !g.is_active(self.clock.now()) {
            return false;
        }

        let Ok(creator) = g.owner.parse::<Principal>() else { return false };
        let server = g.server_id;
        let actor = Actor::Grant { grant: Box::new(g), creator };

        self.can(&actor, Action::FileRead, server).await
    }

    /// Adds transferred bytes to a grant's usage.
    pub async fn grant_usage(&self, actor: &Actor, bytes: u64) {
        if let (Actor::Grant { grant, .. }, Some(repo)) = (actor, self.grants.as_ref())
            && bytes > 0
            && let Err(e) = repo.add_grant_usage(&grant.id, bytes, self.clock.now()).await
        {
            tracing::warn!(error = %e, "grant usage not recorded");
        }
    }

    /// Records a gateway event (connect, disconnect, refused login) for a grant.
    pub async fn grant_event(&self, actor: &Actor, action: &str, outcome: AuditOutcome, details: serde_json::Value) {
        if let Actor::Grant { grant, .. } = actor
            && let Ok(server) = self.server(grant.server_id).await
        {
            self.record(actor, action, &server, outcome, details).await;
        }
    }
}
