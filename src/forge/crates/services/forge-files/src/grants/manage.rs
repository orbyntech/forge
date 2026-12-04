//! Issuing, changing, listing and revoking grants.

use std::collections::HashMap;

use forge_core::files::{FileGrant, NEVER_EXPIRES};
use forge_core::model::AuditOutcome;
use forge_core::model::Server;
use forge_core::{Action, ServerId, Timestamp};
use forge_secrets::crypto::{random_token, sha256_hex};
use serde_json::json;

use crate::{Actor, FileError, FileResult, FileService};

use super::policy::valid_ip_entry;
use super::*;

impl FileService {
    pub(crate) fn grants_repo(&self) -> FileResult<&std::sync::Arc<dyn forge_core::files::FileGrantRepository>> {
        self.grants
            .as_ref()
            .ok_or_else(|| FileError::Invalid("temporary SFTP access is not enabled on this server".into()))
    }

    /// Issues temporary access. Needs a recent MFA check and, right now,
    /// every right the grant carries on every root it covers.
    pub async fn create_grant(&self, actor: &Actor, server_id: ServerId, req: NewGrant) -> FileResult<IssuedGrant> {
        let repo = self.grants_repo()?.clone();

        let Actor::User { ctx, .. } = actor else {
            return Err(FileError::Denied("temporary access cannot issue more access".into()));
        };

        let server = self.server(server_id).await?;

        if !ctx.mfa {
            self.denied(actor, forge_core::audit_actions::FILE_GRANT_CREATE, &server, "MFA required").await;
            return Err(FileError::StepUp("creating SFTP access needs a recent MFA check".into()));
        }

        let now = self.clock.now();
        let minutes = if req.never_expires { None } else { Some(req.expires_in_minutes) };
        let expires_at =
            self.expiry(actor, &server, "file.grant.create", req.never_expires, minutes).await?.unwrap_or(now);
        let token = random_token::<32>();
        let grant = FileGrant {
            id: format!("fg{}", crate::random_hex(8)),
            workspace_id: server.workspace_id,
            server_id,
            name: req.name,
            roots: req.roots,
            write: req.write,
            delete: req.delete,
            token_hash: sha256_hex(token.as_bytes()),
            created_by: actor.key(),
            owner: actor.key(),
            created_at: now,
            expires_at,
            revoked_at: None,
            allowed_ips: req.allowed_ips,
            max_sessions: req.max_sessions,
            bandwidth_kbps: req.bandwidth_kbps,
            transfer_limit: req.transfer_limit,
            bytes_transferred: 0,
            last_used_at: None,
        };
        let grant = self.checked(actor, &server, grant).await?;
        repo.put_grant(&grant).await.map_err(|e| FileError::Internal(e.to_string()))?;
        self.record(
            actor,
            "file.grant.create",
            &server,
            AuditOutcome::Success,
            json!({
                "grant": grant.id, "name": grant.name, "roots": grant.roots, "write": grant.write,
                "delete": grant.delete, "expires_at": grant.expires_at.0, "never_expires": grant.never_expires(),
                "allowed_ips": grant.allowed_ips,
            }),
        )
        .await;

        Ok(IssuedGrant { grant, token })
    }

    /// The expiry asked for: `never` (allowed only when the administrator
    /// enabled it, and only to `file.admin`) or `minutes` from now within
    /// the configured maximum. `None` when neither is given.
    pub(crate) async fn expiry(
        &self,
        actor: &Actor,
        server: &Server,
        action: &str,
        never: bool,
        minutes: Option<u32>,
    ) -> FileResult<Option<Timestamp>> {
        if never {
            if !self.allow_never_expiry {
                self.denied(actor, action, server, "never-expiring access is disabled").await;
                return Err(FileError::Denied(
                    "access that never expires is disabled; an administrator can enable `[sftp] allow_never_expiry`"
                        .into(),
                ));
            }

            if self.require(actor, Action::FileAdmin, server).await.is_err() {
                return Err(FileError::Denied("only file administrators may issue access that never expires".into()));
            }

            return Ok(Some(Timestamp(NEVER_EXPIRES)));
        }

        let Some(m) = minutes else { return Ok(None) };
        if m == 0 || i64::from(m) > self.max_grant_minutes {
            return Err(FileError::Invalid(format!(
                "the expiry must be between 1 minute and {} hours",
                self.max_grant_minutes / 60
            )));
        }

        Ok(Some(Timestamp(self.clock.now().0 + i64::from(m) * 60_000)))
    }

    /// Normalises and validates a grant's settings. The issuer must hold
    /// everything the grant carries, on every root, right now.
    pub(crate) async fn checked(&self, actor: &Actor, server: &Server, mut g: FileGrant) -> FileResult<FileGrant> {
        g.name = g.name.trim().to_owned();

        if g.name.is_empty() || g.name.len() > 120 {
            return Err(FileError::Invalid("the name must be 1–120 characters".into()));
        }

        g.roots.sort();
        g.roots.dedup();

        if g.roots.is_empty() || g.roots.len() > 8 {
            return Err(FileError::Invalid("choose between 1 and 8 roots".into()));
        }

        if g.max_sessions == 0 || g.max_sessions > 10 {
            return Err(FileError::Invalid("allow between 1 and 10 sessions".into()));
        }

        g.allowed_ips = g.allowed_ips.iter().map(|s| s.trim().to_owned()).filter(|s| !s.is_empty()).collect();

        if g.allowed_ips.len() > 32 || !g.allowed_ips.iter().all(|e| valid_ip_entry(e)) {
            return Err(FileError::Invalid("allowed addresses must be IPs or CIDR ranges (at most 32)".into()));
        }

        if g.bandwidth_kbps == Some(0) || g.transfer_limit == Some(0) {
            return Err(FileError::Invalid("limits must be greater than 0".into()));
        }

        let mut needed = vec![Action::FileRead];

        if g.write {
            needed.push(Action::FileWrite);
        }

        if g.delete {
            needed.push(Action::FileDelete);
        }

        for a in &needed {
            self.require(actor, *a, server).await?;
        }

        for r in &g.roots {
            let resolved = self.resolve(actor, server, r).await?;
            if resolved.read_only && (g.write || g.delete) {
                return Err(FileError::Invalid(format!("root `{r}` is read-only; issue read-only access to it")));
            }
        }

        Ok(g)
    }

    /// A grant of this server the caller may manage: its creator, or
    /// `file.admin`. Changing it also needs a recent MFA check.
    pub(crate) async fn managed_grant(
        &self,
        actor: &Actor,
        server: &Server,
        id: &str,
        action: &str,
        needs_mfa: bool,
    ) -> FileResult<FileGrant> {
        let repo = self.grants_repo()?.clone();

        let Actor::User { ctx, .. } = actor else {
            return Err(FileError::Denied("temporary access cannot manage access".into()));
        };

        let g = repo
            .get_grant(id)
            .await
            .map_err(|e| FileError::Internal(e.to_string()))?
            .filter(|g| g.server_id == server.id)
            .ok_or_else(|| FileError::NotFound("access not found".into()))?;

        if g.created_by != actor.key() && g.owner != actor.key() {
            self.require(actor, Action::FileAdmin, server).await?;
        }

        if needs_mfa && !ctx.mfa {
            self.denied(actor, action, server, "MFA required").await;
            return Err(FileError::StepUp("changing SFTP access needs a recent MFA check".into()));
        }

        Ok(g)
    }

    /// Changes a grant without changing its password. Same rules as issuing
    /// it; open sessions close when access narrows, so they reconnect with
    /// the new settings (every operation re-reads the grant anyway).
    pub async fn update_grant(
        &self,
        actor: &Actor,
        server_id: ServerId,
        id: &str,
        changes: GrantChanges,
    ) -> FileResult<FileGrant> {
        let repo = self.grants_repo()?.clone();
        let server = self.server(server_id).await?;
        let before = self.managed_grant(actor, &server, id, "file.grant.update", true).await?;
        if before.revoked_at.is_some() {
            return Err(FileError::Conflict("revoked access cannot be changed".into()));
        }

        let mut after = before.clone();

        if let Some(v) = changes.name {
            after.name = v;
        }

        if let Some(v) = changes.roots {
            after.roots = v;
        }

        if let Some(v) = changes.write {
            after.write = v;
        }

        if let Some(v) = changes.delete {
            after.delete = v;
        }

        if let Some(v) = changes.allowed_ips {
            after.allowed_ips = v;
        }

        if let Some(v) = changes.max_sessions {
            after.max_sessions = v;
        }

        if let Some(v) = changes.bandwidth_kbps {
            after.bandwidth_kbps = v;
        }

        if let Some(v) = changes.transfer_limit {
            after.transfer_limit = v;
        }

        let never = changes.never_expires == Some(true);

        if changes.never_expires == Some(false) && changes.expires_in_minutes.is_none() && before.never_expires() {
            return Err(FileError::Invalid("give `expires_in_minutes` to set an expiry".into()));
        }

        let minutes = if never { None } else { changes.expires_in_minutes };
        if let Some(at) = self.expiry(actor, &server, "file.grant.update", never, minutes).await? {
            after.expires_at = at;
        }

        let mut after = self.checked(actor, &server, after).await?;

        // Widening makes the editor the owner: the grant then acts with the
        // editor's rights, never with rights its previous owner did not hold.
        if widens(&before, &after) {
            after.owner = actor.key();
        }

        let diff = grant_diff(&before, &after);
        if diff.is_empty() {
            return Ok(before);
        }

        repo.put_grant(&after).await.map_err(|e| FileError::Internal(e.to_string()))?;

        // A new owner also means open sessions act for someone else: close them.
        let narrowed = narrows(&before, &after) || before.owner != after.owner;
        self.record(
            actor,
            "file.grant.update",
            &server,
            AuditOutcome::Success,
            json!({ "grant": after.id, "changes": diff, "sessions_closed": narrowed }),
        )
        .await;

        if narrowed {
            let _ = self.grant_drops.send(after.id.clone());
        }

        Ok(after)
    }

    /// Replaces a grant's password; the new one is in this answer only.
    /// Open sessions close.
    pub async fn reset_grant_password(&self, actor: &Actor, server_id: ServerId, id: &str) -> FileResult<IssuedGrant> {
        let repo = self.grants_repo()?.clone();
        let server = self.server(server_id).await?;
        let mut g = self.managed_grant(actor, &server, id, "file.grant.reset_password", true).await?;
        if g.revoked_at.is_some() {
            return Err(FileError::Conflict("revoked access cannot be changed".into()));
        }

        let token = random_token::<32>();
        g.token_hash = sha256_hex(token.as_bytes());
        repo.put_grant(&g).await.map_err(|e| FileError::Internal(e.to_string()))?;
        self.record(
            actor,
            forge_core::audit_actions::FILE_GRANT_RESET_PASSWORD,
            &server,
            AuditOutcome::Success,
            json!({ "grant": g.id }),
        )
        .await;
        let _ = self.grant_drops.send(g.id.clone());

        Ok(IssuedGrant { grant: g, token })
    }

    /// Grants on a server: all of them with `file.admin`, else the caller's own.
    pub async fn list_grants(&self, actor: &Actor, server_id: ServerId) -> FileResult<Vec<FileGrant>> {
        let repo = self.grants_repo()?.clone();
        let server = self.server(server_id).await?;
        self.require(actor, Action::FileRead, &server).await?;
        let admin = self.can(actor, Action::FileAdmin, server_id).await;
        let all = repo.list_grants(server_id).await.map_err(|e| FileError::Internal(e.to_string()))?;
        let me = actor.key();

        Ok(all.into_iter().filter(|g| admin || g.created_by == me || g.owner == me).collect())
    }

    /// One grant, visible as in [`Self::list_grants`].
    pub async fn get_grant(&self, actor: &Actor, server_id: ServerId, id: &str) -> FileResult<FileGrant> {
        self.list_grants(actor, server_id)
            .await?
            .into_iter()
            .find(|g| g.id == id)
            .ok_or_else(|| FileError::NotFound("access not found".into()))
    }

    /// Grants across the fleet the caller may see, with their server: on
    /// each server where the caller holds `file.read`, all grants with
    /// `file.admin`, else the caller's own. Servers it cannot see are
    /// skipped silently (no denial per server).
    pub async fn list_all_grants(&self, actor: &Actor) -> FileResult<Vec<(FileGrant, Server)>> {
        let repo = self.grants_repo()?.clone();
        let all = repo.list_all_grants().await.map_err(|e| FileError::Internal(e.to_string()))?;
        let mut seen: HashMap<ServerId, Option<(Server, bool)>> = HashMap::new();
        let mut out = Vec::new();
        let mut ids: Vec<ServerId> = all.iter().map(|g| g.server_id).collect();
        ids.sort_unstable();
        ids.dedup();

        for id in ids {
            let entry = match self.servers.get_server(id).await {
                Ok(s) if self.can(actor, Action::FileRead, s.id).await => {
                    let admin = self.can(actor, Action::FileAdmin, s.id).await;
                    Some((s, admin))
                }
                _ => None,
            };

            seen.insert(id, entry);
        }

        for g in all {
            if let Some(Some((s, admin))) = seen.get(&g.server_id)
                && (*admin || g.created_by == actor.key() || g.owner == actor.key())
            {
                let s = s.clone();
                out.push((g, s));
            }
        }

        Ok(out)
    }

    /// Whether the caller may issue access that never expires on a server
    /// (enabled by the administrator, and `file.admin`). Not audited.
    pub async fn can_issue_never_expiring(&self, actor: &Actor, server_id: ServerId) -> bool {
        self.allow_never_expiry && self.can(actor, Action::FileAdmin, server_id).await
    }

    /// Revokes a grant (its creator, or `file.admin`). Open sessions close
    /// at once.
    pub async fn revoke_grant(&self, actor: &Actor, server_id: ServerId, id: &str) -> FileResult<FileGrant> {
        let repo = self.grants_repo()?.clone();
        let server = self.server(server_id).await?;
        let mut g = self.managed_grant(actor, &server, id, "file.grant.revoke", false).await?;
        if g.revoked_at.is_none() {
            g.revoked_at = Some(self.clock.now());
            repo.put_grant(&g).await.map_err(|e| FileError::Internal(e.to_string()))?;
        }

        self.record(
            actor,
            forge_core::audit_actions::FILE_GRANT_REVOKE,
            &server,
            AuditOutcome::Success,
            json!({ "grant": g.id }),
        )
        .await;
        let _ = self.grant_drops.send(g.id.clone());

        Ok(g)
    }
}
