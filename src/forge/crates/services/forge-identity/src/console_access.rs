//! What the signed-in caller may open in the web console: one boolean per
//! gated navigation entry, so the console hides what the server would
//! refuse. The server stays the authority; every page's endpoints still
//! authorize each request.
//!
//! Two kinds of checks, both batched:
//!
//! * **Exact**: the action the page's main endpoint authorizes, on the
//!   resource it authorizes (the workspace or the platform), asked of the
//!   real authorizer. Asked as if the session were MFA-verified: the MFA
//!   guardrail decides a request, not whether the console shows the page,
//!   so a session without MFA still sees the entry and is asked to step up
//!   when it acts.
//! * **Anywhere**: pages whose lists the server filters per row (nodes,
//!   environments, stores…). True when one of the caller's role bindings
//!   (read from the Cedar role groups) or unexpired access-profile
//!   assignments (the latest revision of an active profile, the one the
//!   engine links) grants the action at any scope. No entity is scanned, so
//!   a user with a role or a profile on one cluster or one environment sees
//!   the section and the list shows what they can see.

use std::collections::HashSet;
use std::sync::Arc;

use forge_core::permissions::{AccessPolicy, PermissionRepository, ProfileAssignment};
use forge_core::ports::{Authorizer, ResourceResolver, RoleBindingRepository};
use forge_core::{
    AccessRequest, Action, AuthzContext, Clock, DomainError, DomainResult, EntityKind, EntityRef, Principal, Role,
    Timestamp, UserId, WorkspaceId,
};
use serde::Serialize;

/// Navigation capabilities of one user. Each field names the Cedar action
/// it stands for; see `reference/rest-api.md` (`GET /me/capabilities`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ConsoleCapabilities {
    /// `view` anywhere: clusters, nodes, services, environments,
    /// services, stacks, DNS, ingress, installed packages, jobs.
    pub fleet_view: bool,
    /// `terminal.open` anywhere: the Terminal page.
    pub terminal: bool,
    /// `package.manage` anywhere: the App Store.
    pub package_install: bool,
    /// `server.manage` anywhere: package updates.
    pub software_updates: bool,
    /// `file.read` anywhere: SFTP access.
    pub sftp_access: bool,
    /// `network.tunnel` anywhere, or `access.manage` on the workspace: Tunnels.
    pub tunnels: bool,
    /// `alert.view` on the workspace: Alerts.
    pub alerts_view: bool,
    /// `alert.manage` on the workspace.
    pub alerts_manage: bool,
    /// `notification.manage` on the workspace.
    pub notifications_manage: bool,
    /// `audit.read` on the platform or on the workspace's audit log: Audit
    /// log. Without [`Self::audit_platform`] the console reads only the
    /// workspace's entries (`?workspace=`).
    pub audit_view: bool,
    /// `audit.read` on the platform: the whole log and chain verification.
    pub audit_platform: bool,
    /// `user.manage` on the workspace: Members & roles.
    pub users_manage: bool,
    /// `access.manage` on the workspace: access profiles, service accounts.
    pub access_manage: bool,
    /// A `platform_admin` binding: Credential vault.
    pub vault: bool,
    /// `system.update` on the platform: Forge updates.
    pub forge_updates: bool,
    /// `analytics.configure` on the platform: change analytics settings.
    pub analytics_configure: bool,
    /// `view` on the platform: Plugins.
    pub plugins: bool,
    /// `view` on the platform: server Settings.
    pub platform_settings: bool,
}

/// Computes [`ConsoleCapabilities`] from ports.
#[derive(Debug)]
pub struct ConsoleAccess<'a> {
    pub bindings: &'a dyn RoleBindingRepository,
    /// Access profiles and their assignments.
    pub permissions: &'a dyn PermissionRepository,
    pub policy: &'a dyn AccessPolicy,
    pub authz: &'a dyn Authorizer,
}

/// Exact probes, in the order [`ConsoleAccess::for_user`] reads them.
const EXACT: [(Action, Scope); 10] = [
    (Action::AlertView, Scope::Workspace),
    (Action::AlertManage, Scope::Workspace),
    (Action::NotificationManage, Scope::Workspace),
    (Action::AuditRead, Scope::Platform),
    (Action::UserManage, Scope::Workspace),
    (Action::AccessManage, Scope::Workspace),
    (Action::SystemUpdate, Scope::Platform),
    (Action::AnalyticsConfigure, Scope::Platform),
    (Action::View, Scope::Platform),
    (Action::AuditRead, Scope::WorkspaceAudit),
];

#[derive(Debug, Clone, Copy)]
enum Scope {
    Platform,
    Workspace,
    /// The workspace's audit log, the resource `GET /audit?workspace=` authorizes.
    WorkspaceAudit,
}

/// Whether `user` holds any role binding on the platform, on workspace `ws`,
/// or on something inside it (a cluster, environment, node…). Such a member
/// may read the workspace's own record even without `view` on the whole
/// workspace: the console needs it to load at all. A binding whose scope no
/// longer resolves does not count.
pub async fn is_member(
    bindings: &dyn RoleBindingRepository,
    resolver: &dyn ResourceResolver,
    user: UserId,
    ws: WorkspaceId,
) -> DomainResult<bool> {
    for b in bindings.list_bindings_for_user(user).await? {
        if within(resolver, &b.scope, ws).await? {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Whether `scope` is the platform, workspace `ws` or something inside it.
/// A scope that no longer resolves is not.
async fn within(resolver: &dyn ResourceResolver, scope: &EntityRef, ws: WorkspaceId) -> DomainResult<bool> {
    let ws_ref = EntityRef::new(EntityKind::Workspace, ws);

    if scope.kind == EntityKind::Platform || *scope == ws_ref {
        return Ok(true);
    }

    match resolver.resolve(scope).await {
        Ok(r) => Ok(r.ancestors.contains(&ws_ref)),
        Err(DomainError::NotFound(_) | DomainError::Invalid(_)) => Ok(false),
        Err(e) => Err(e),
    }
}

/// The unexpired access-profile assignments that grant to `user`, directly
/// or through one of their groups.
async fn assignments_of(
    permissions: &dyn PermissionRepository,
    user: UserId,
    now: Timestamp,
) -> DomainResult<Vec<ProfileAssignment>> {
    let groups: HashSet<_> =
        permissions.list_memberships().await?.into_iter().filter(|(_, u)| *u == user).map(|(g, _)| g).collect();
    let mine = permissions
        .list_assignments()
        .await?
        .into_iter()
        .filter(|a| a.user_id == Some(user) || a.group_id.is_some_and(|g| groups.contains(&g)))
        .filter(|a| !a.expired(now))
        .collect();

    Ok(mine)
}

/// The actions `user`'s unexpired assignments grant at any scope: each
/// assigned profile's latest revision, as the engine links it. An archived
/// profile grants nothing.
async fn assigned_actions(
    permissions: &dyn PermissionRepository,
    user: UserId,
    now: Timestamp,
) -> DomainResult<HashSet<Action>> {
    let profiles: HashSet<_> =
        assignments_of(permissions, user, now).await?.into_iter().map(|a| a.profile_id).collect();
    let mut out = HashSet::new();

    for id in profiles {
        let Some(p) = permissions.get_profile(id).await? else { continue };

        if p.archived_at.is_some() {
            continue;
        }

        if let Some(rev) = permissions.get_revision(p.id, p.revision).await? {
            out.extend(rev.actions);
        }
    }

    Ok(out)
}

/// Whether `user` holds an unexpired access-profile assignment, directly or
/// through a group, on the platform, on workspace `ws` or on something
/// inside it: a service account scoped to one service, for example.
pub async fn is_assignee(
    permissions: &dyn PermissionRepository,
    resolver: &dyn ResourceResolver,
    user: UserId,
    ws: WorkspaceId,
    now: Timestamp,
) -> DomainResult<bool> {
    for a in assignments_of(permissions, user, now).await? {
        if within(resolver, &a.scope, ws).await? {
            return Ok(true);
        }
    }

    Ok(false)
}

/// Whether `user` may read workspace `ws`'s own record (`GET /workspace`)
/// without `view` on it: a member ([`is_member`]) or an assignee
/// ([`is_assignee`]). The CLI reads the record to check that a token
/// reached the deployment it expects, so a service account scoped to one
/// service must pass too.
pub async fn reads_workspace<S>(store: &S, user: UserId, ws: WorkspaceId, now: Timestamp) -> DomainResult<bool>
where
    S: RoleBindingRepository + PermissionRepository + ResourceResolver,
{
    reaches(store, store, store, Reach { user, ws, now }).await
}

/// Who asks to reach which workspace, and when.
#[derive(Debug, Clone, Copy)]
struct Reach {
    user: UserId,
    ws: WorkspaceId,
    now: Timestamp,
}

/// The one definition of "reaches the workspace": [`is_member`] or
/// [`is_assignee`].
async fn reaches(
    bindings: &dyn RoleBindingRepository,
    permissions: &dyn PermissionRepository,
    resolver: &dyn ResourceResolver,
    r: Reach,
) -> DomainResult<bool> {
    if is_member(bindings, resolver, r.user, r.ws).await? {
        return Ok(true);
    }

    is_assignee(permissions, resolver, r.user, r.ws, r.now).await
}

/// Whether a user holds anything in a workspace, through a role binding or
/// an access-profile assignment, for the list endpoints that let any such
/// user in and then filter each row by `view` on it (clusters, sites,
/// certificates, the local name suffix). Reads the time from the clock.
#[derive(Debug, Clone)]
pub struct WorkspaceReach {
    pub bindings: Arc<dyn RoleBindingRepository>,
    pub permissions: Arc<dyn PermissionRepository>,
    pub resolver: Arc<dyn ResourceResolver>,
    pub clock: Arc<dyn Clock>,
}

impl WorkspaceReach {
    /// Whether `user` holds a role binding or an unexpired access-profile
    /// assignment on the platform, on workspace `ws` or inside it.
    pub async fn reaches(&self, user: UserId, ws: WorkspaceId) -> DomainResult<bool> {
        let r = Reach { user, ws, now: self.clock.now() };

        reaches(self.bindings.as_ref(), self.permissions.as_ref(), self.resolver.as_ref(), r).await
    }
}

impl ConsoleAccess<'_> {
    /// The capabilities of `user` in the deployment's workspace `ws` at
    /// `now` (assignments expired by then grant nothing).
    pub async fn for_user(&self, user: UserId, ws: WorkspaceId, now: Timestamp) -> DomainResult<ConsoleCapabilities> {
        let bindings = self.bindings.list_bindings_for_user(user).await?;
        let roles: HashSet<Role> = bindings.iter().map(|b| b.role).collect();
        let mut anywhere = assigned_actions(self.permissions, user, now).await?;

        for role in &roles {
            anywhere.extend(self.policy.role_actions(*role)?);
        }

        // MFA-verified context on purpose: see the module documentation.
        let ctx = AuthzContext { mfa: true };
        let ws_ref = EntityRef::new(EntityKind::Workspace, ws);
        let reqs: Vec<AccessRequest> = EXACT
            .iter()
            .map(|(action, scope)| {
                let resource = match scope {
                    Scope::Platform => EntityRef::platform(),
                    Scope::Workspace => ws_ref.clone(),
                    Scope::WorkspaceAudit => EntityRef::new(EntityKind::AuditLog, ws),
                };

                AccessRequest::new(Principal::User(user), *action, resource, ctx)
            })
            .collect();
        let exact = self.authz.is_allowed_many(&reqs).await;
        let at = |i: usize| exact.get(i).copied().unwrap_or(false);
        let any = |a: Action| anywhere.contains(&a);

        let access_manage = at(5);
        let audit_platform = at(3);

        Ok(ConsoleCapabilities {
            fleet_view: any(Action::View),
            terminal: any(Action::TerminalOpen),
            package_install: any(Action::PackageManage),
            software_updates: any(Action::ServerManage),
            sftp_access: any(Action::FileRead),
            tunnels: any(Action::NetworkTunnel) || access_manage,
            alerts_view: at(0),
            alerts_manage: at(1),
            notifications_manage: at(2),
            audit_view: audit_platform || at(9),
            audit_platform,
            users_manage: at(4),
            access_manage,
            // The vault endpoints check for a platform_admin binding.
            vault: roles.contains(&Role::PlatformAdmin),
            forge_updates: at(6),
            analytics_configure: at(7),
            plugins: at(8),
            platform_settings: at(8),
        })
    }
}
