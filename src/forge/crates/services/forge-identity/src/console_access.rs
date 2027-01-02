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
//!   the section and the list shows what they can see. For `view` the kind
//!   of scope matters too: a role on one service opens the service pages,
//!   not the cluster pages.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use forge_core::permissions::{AccessPolicy, PermissionRepository, ProfileAssignment};
use forge_core::ports::{
    ApprovalRepository, Authorizer, ConnectorRepository, ResourceResolver, RoleBindingRepository, ServerRepository,
};
use forge_core::remote_requests::{RemoteRequestRepository, RequestFilter};
use forge_core::{
    AccessRequest, Action, AuthzContext, Clock, DomainError, DomainResult, EntityKind, EntityRef, Principal, Role,
    Timestamp, UserId, WorkspaceId,
};
use serde::Serialize;

/// Navigation capabilities of one user. Each field names the Cedar action
/// it stands for; see `reference/rest-api.md` (`GET /me/capabilities`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct ConsoleCapabilities {
    /// `view` anywhere, whatever the scope.
    pub fleet_view: bool,
    /// `view` on a service or something that holds services: Services.
    pub services_view: bool,
    /// `view` on an environment, a project or wider: Projects, stacks.
    pub projects_view: bool,
    /// `view` on a node, a cluster or wider: clusters, networks, ingress, DNS.
    pub infrastructure_view: bool,
    /// [`Self::infrastructure_view`], or `view` on a node through the
    /// environment it is assigned to: nodes, Docker, installed packages.
    pub nodes_view: bool,
    /// `view` on more than single services, or on a service whose jobs the
    /// user may start: Jobs.
    pub jobs_view: bool,
    /// `log.read` anywhere: Logs.
    pub logs_view: bool,
    /// `remote.approve` anywhere, or the user has a request for a node, an
    /// AI connector or a request from one: Approvals. The page itself opens
    /// for everyone, on their own requests.
    pub approvals: bool,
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
    /// `remote.history` on the workspace: everybody's terminals and commands.
    pub history_view: bool,
    /// `remote.replay` on the workspace: recordings of terminals.
    pub recordings_view: bool,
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
    /// `analytics.query` on the workspace: the size of the analytics store
    /// and SQL on it.
    pub analytics_query: bool,
    /// `view` on the platform: Plugins.
    pub plugins: bool,
    /// `view` on the platform: server Settings.
    pub platform_settings: bool,
    /// A `platform_admin` binding on the platform: Settings, Data store.
    pub data_store: bool,
}

/// Computes [`ConsoleCapabilities`] from ports.
#[derive(Debug)]
pub struct ConsoleAccess<'a> {
    pub bindings: &'a dyn RoleBindingRepository,
    /// Access profiles and their assignments.
    pub permissions: &'a dyn PermissionRepository,
    pub policy: &'a dyn AccessPolicy,
    pub authz: &'a dyn Authorizer,
    pub servers: &'a dyn ServerRepository,
    pub connectors: &'a dyn ConnectorRepository,
    pub approvals: &'a dyn ApprovalRepository,
    pub requests: &'a dyn RemoteRequestRepository,
}

/// The actions that start a job on a service.
const SERVICE_JOBS: [Action; 3] = [Action::Deploy, Action::JobCreate, Action::JobRetry];

/// The kinds of scope each action is granted at.
#[derive(Debug, Default)]
struct Grants(HashMap<Action, HashSet<EntityKind>>);

impl Grants {
    fn add(&mut self, actions: impl IntoIterator<Item = Action>, scope: EntityKind) {
        for a in actions {
            self.0.entry(a).or_default().insert(scope);
        }
    }

    /// Whether `action` is granted at any scope.
    fn any(&self, action: Action) -> bool {
        self.0.contains_key(&action)
    }

    /// Whether `action` is granted on the platform, the workspace or one of
    /// `kinds`.
    fn on(&self, action: Action, kinds: &[EntityKind]) -> bool {
        self.0.get(&action).is_some_and(|granted| {
            granted.iter().any(|k| matches!(k, EntityKind::Platform | EntityKind::Workspace) || kinds.contains(k))
        })
    }
}

/// Exact probes, in the order [`ConsoleAccess::for_user`] reads them.
const EXACT: [(Action, Scope); 13] = [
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
    (Action::AnalyticsQuery, Scope::Workspace),
    (Action::RemoteHistory, Scope::Workspace),
    (Action::RemoteReplay, Scope::Workspace),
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

/// Adds what `user`'s unexpired assignments grant: each assigned profile's
/// latest revision, as the engine links it. An archived profile grants
/// nothing.
async fn add_assigned(
    grants: &mut Grants,
    permissions: &dyn PermissionRepository,
    user: UserId,
    now: Timestamp,
) -> DomainResult<()> {
    let mut scopes: HashMap<_, HashSet<EntityKind>> = HashMap::new();

    for a in assignments_of(permissions, user, now).await? {
        scopes.entry(a.profile_id).or_default().insert(a.scope.kind);
    }

    for (id, kinds) in scopes {
        let Some(p) = permissions.get_profile(id).await? else { continue };

        if p.archived_at.is_some() {
            continue;
        }

        if let Some(rev) = permissions.get_revision(p.id, p.revision).await? {
            for kind in kinds {
                grants.add(rev.actions.iter().copied(), kind);
            }
        }
    }

    Ok(())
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
    /// Whether `user` may view a node through the environment it is assigned
    /// to. Asked only when their scopes do not reach nodes on their own.
    async fn views_assigned_node(&self, user: UserId, ws: WorkspaceId) -> DomainResult<bool> {
        let reqs: Vec<AccessRequest> = self
            .servers
            .list_servers(Some(ws))
            .await?
            .into_iter()
            .filter(|s| s.environment_id.is_some())
            .map(|s| {
                let ctx = AuthzContext { mfa: true };

                AccessRequest::new(Principal::User(user), Action::View, EntityRef::server(s.id), ctx)
            })
            .collect();

        Ok(self.authz.is_allowed_many(&reqs).await.contains(&true))
    }

    /// Whether `user` or an AI connector of theirs asked for an approval, or
    /// such a connector can.
    async fn has_approvals(&self, user: UserId) -> DomainResult<bool> {
        let theirs = RequestFilter { requester: Some(user), status: None, limit: 1 };

        if !self.requests.remote_requests(&theirs).await?.is_empty() {
            return Ok(true);
        }

        let connected = self.connectors.list_connections(Some(user)).await?.iter().any(|c| c.revoked_at.is_none());

        Ok(connected || !self.approvals.list_approvals(Some(user), None, 1).await?.is_empty())
    }

    /// The capabilities of `user` in the deployment's workspace `ws` at
    /// `now` (assignments expired by then grant nothing).
    pub async fn for_user(&self, user: UserId, ws: WorkspaceId, now: Timestamp) -> DomainResult<ConsoleCapabilities> {
        let bindings = self.bindings.list_bindings_for_user(user).await?;
        let roles: HashSet<Role> = bindings.iter().map(|b| b.role).collect();
        let mut grants = Grants::default();
        add_assigned(&mut grants, self.permissions, user, now).await?;

        for b in &bindings {
            grants.add(self.policy.role_actions(b.role)?, b.scope.kind);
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
        let any = |a: Action| grants.any(a);
        let in_projects = [EntityKind::Project, EntityKind::Environment];
        let projects_view = grants.on(Action::View, &in_projects);
        let services_view = projects_view || grants.on(Action::View, &[EntityKind::Service]);
        let infrastructure_view = grants.on(Action::View, &[EntityKind::Cluster, EntityKind::Server]);
        let nodes_view = infrastructure_view || (projects_view && self.views_assigned_node(user, ws).await?);

        let access_manage = at(5);
        let audit_platform = at(3);

        Ok(ConsoleCapabilities {
            fleet_view: any(Action::View),
            services_view,
            projects_view,
            infrastructure_view,
            nodes_view,
            jobs_view: projects_view
                || infrastructure_view
                || (services_view && SERVICE_JOBS.into_iter().any(|a| grants.any(a))),
            logs_view: any(Action::LogRead),
            approvals: any(Action::RemoteApprove) || self.has_approvals(user).await?,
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
            history_view: at(11),
            recordings_view: at(12),
            users_manage: at(4),
            access_manage,
            // The vault endpoints check for a platform_admin binding.
            vault: roles.contains(&Role::PlatformAdmin),
            forge_updates: at(6),
            analytics_configure: at(7),
            analytics_query: at(10),
            plugins: at(8),
            platform_settings: at(8),
            // The data store endpoints check for this binding too.
            data_store: bindings.iter().any(|b| b.role == Role::PlatformAdmin && b.scope == EntityRef::platform()),
        })
    }
}
