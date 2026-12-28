#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests: unwrap and expect are fine in test code (CLAUDE.md)"
)]

//! Access-profile assignments count like role bindings: a user who holds
//! only a profile reaches the workspace (`WorkspaceReach`) and the console
//! capabilities follow the profile's actions, no more. Real SQLite store.

use std::sync::Arc;

use async_trait::async_trait;
use forge_core::model::User;
use forge_core::permissions::{
    AccessPolicy, Group, PermissionProfile, PermissionRepository, ProfileAssignment, ProfileRevision,
};
use forge_core::ports::{Authorizer, UserRepository};
use forge_core::{
    AccessRequest, Action, DomainError, DomainResult, EntityRef, GroupId, ManualClock, PermissionProfileId,
    ProfileAssignmentId, Role, Timestamp, UserId, WorkspaceId,
};
use forge_identity::console_access::{ConsoleAccess, ConsoleCapabilities, WorkspaceReach};
use forge_store::Store;

const NOW: Timestamp = Timestamp(1_000);

/// No role grants anything: only profiles count.
#[derive(Debug)]
struct NoRoles;

impl AccessPolicy for NoRoles {
    fn role_actions(&self, _: Role) -> DomainResult<Vec<Action>> {
        Ok(Vec::new())
    }

    fn add_profile_revision(&self, _: PermissionProfileId, _: u32, _: &[Action]) -> DomainResult<()> {
        Ok(())
    }

    fn link_assignment(&self, _: &ProfileAssignment, _: u32) -> DomainResult<()> {
        Ok(())
    }

    fn unlink_assignment(&self, _: ProfileAssignmentId) -> DomainResult<()> {
        Ok(())
    }

    fn set_memberships(&self, _: &[(GroupId, UserId)]) {}

    fn add_member(&self, _: GroupId, _: UserId) {}

    fn remove_member(&self, _: GroupId, _: UserId) {}

    fn drop_group(&self, _: GroupId) {}
}

/// Denies every exact probe.
#[derive(Debug)]
struct DenyAll;

#[async_trait]
impl Authorizer for DenyAll {
    async fn authorize(&self, _: &AccessRequest) -> DomainResult<()> {
        Err(DomainError::Denied("no".into()))
    }
}

struct Fixture {
    store: Arc<Store>,
    ws: WorkspaceId,
    _dir: tempfile::TempDir,
}

async fn fixture() -> Fixture {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("p.db")).await.unwrap());

    Fixture { store, ws: WorkspaceId::new(), _dir: dir }
}

async fn user(s: &Store, name: &str) -> UserId {
    let u = User {
        id: UserId::new(),
        username: Some(name.into()),
        email: None,
        display_name: name.into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled: false,
        created_at: Timestamp(1),
    };
    s.create_user(&u).await.unwrap();

    u.id
}

async fn profile(s: &Store, name: &str, actions: Vec<Action>) -> PermissionProfileId {
    let id = PermissionProfileId::new();
    let p = PermissionProfile {
        id,
        name: name.into(),
        description: String::new(),
        builtin: false,
        revision: 1,
        archived_at: None,
        created_by: "user:x".into(),
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    };
    let rev =
        ProfileRevision { profile_id: id, revision: 1, actions, created_by: "user:x".into(), created_at: p.created_at };
    s.create_profile(&p, &rev).await.unwrap();

    id
}

/// Who an assignment grants to, and until when.
struct Grant {
    user: Option<UserId>,
    group: Option<GroupId>,
    expires_at: Option<Timestamp>,
}

async fn assign(s: &Store, profile: PermissionProfileId, scope: EntityRef, g: Grant) {
    let a = ProfileAssignment {
        id: ProfileAssignmentId::new(),
        user_id: g.user,
        group_id: g.group,
        profile_id: profile,
        scope,
        expires_at: g.expires_at,
        window: None,
        created_by: "user:x".into(),
        created_at: Timestamp(1),
    };
    s.create_assignment(&a, 1).await.unwrap();
}

fn direct(user: UserId) -> Grant {
    Grant { user: Some(user), group: None, expires_at: None }
}

async fn caps(f: &Fixture, user: UserId) -> ConsoleCapabilities {
    let store = f.store.as_ref();
    let access = ConsoleAccess {
        bindings: store,
        permissions: store,
        policy: &NoRoles,
        authz: &DenyAll,
        servers: store,
        connectors: store,
        approvals: store,
        requests: store,
    };

    access.for_user(user, f.ws, NOW).await.unwrap()
}

fn reach(f: &Fixture) -> WorkspaceReach {
    WorkspaceReach {
        bindings: f.store.clone(),
        permissions: f.store.clone(),
        resolver: f.store.clone(),
        clock: Arc::new(ManualClock::new(NOW)),
    }
}

#[tokio::test]
async fn a_profile_alone_reaches_the_workspace_and_an_unrelated_user_does_not() {
    let f = fixture().await;
    let alice = user(&f.store, "alice").await;
    let mallory = user(&f.store, "mallory").await;
    let readers = profile(&f.store, "Readers", vec![Action::View]).await;
    assign(&f.store, readers, EntityRef::workspace(f.ws), direct(alice)).await;

    let r = reach(&f);
    assert!(r.reaches(alice, f.ws).await.unwrap());
    assert!(!r.reaches(mallory, f.ws).await.unwrap());
    assert!(!r.reaches(alice, WorkspaceId::new()).await.unwrap(), "another workspace is not reached");
}

#[tokio::test]
async fn an_expired_assignment_reaches_nothing() {
    let f = fixture().await;
    let bob = user(&f.store, "bob").await;
    let readers = profile(&f.store, "Readers", vec![Action::View, Action::TerminalOpen]).await;
    let expired = Grant { user: Some(bob), group: None, expires_at: Some(NOW) };
    assign(&f.store, readers, EntityRef::workspace(f.ws), expired).await;

    assert!(!reach(&f).reaches(bob, f.ws).await.unwrap());
    assert_eq!(caps(&f, bob).await, ConsoleCapabilities::default());
}

#[tokio::test]
async fn console_capabilities_follow_the_profile_and_no_further() {
    let f = fixture().await;
    let carol = user(&f.store, "carol").await;
    let mallory = user(&f.store, "mallory").await;
    let ops = profile(&f.store, "Shell", vec![Action::View, Action::TerminalOpen, Action::FileRead]).await;
    assign(&f.store, ops, EntityRef::workspace(f.ws), direct(carol)).await;

    let c = caps(&f, carol).await;
    assert!(c.fleet_view && c.terminal && c.sftp_access, "{c:?}");
    assert!(!c.package_install && !c.software_updates && !c.tunnels, "only what the profile lists: {c:?}");
    assert!(!c.users_manage && !c.access_manage && !c.vault, "{c:?}");

    assert_eq!(caps(&f, mallory).await, ConsoleCapabilities::default());
}

#[tokio::test]
async fn a_group_assignment_counts_for_its_members_and_an_archived_profile_for_nobody() {
    let f = fixture().await;
    let dave = user(&f.store, "dave").await;
    let group = Group {
        id: GroupId::new(),
        name: "tunnelers".into(),
        description: String::new(),
        created_by: "user:x".into(),
        created_at: Timestamp(1),
    };
    f.store.create_group(&group).await.unwrap();
    f.store.add_member(group.id, dave, Timestamp(1)).await.unwrap();
    let tunnels = profile(&f.store, "Tunnels", vec![Action::NetworkTunnel]).await;
    let via_group = Grant { user: None, group: Some(group.id), expires_at: None };
    assign(&f.store, tunnels, EntityRef::workspace(f.ws), via_group).await;

    assert!(reach(&f).reaches(dave, f.ws).await.unwrap());
    let c = caps(&f, dave).await;
    assert!(c.tunnels && !c.terminal, "{c:?}");

    // An archived profile grants nothing, so the capability goes with it.
    f.store.archive_profile(tunnels, Timestamp(2)).await.unwrap();
    assert!(!caps(&f, dave).await.tunnels);
}

/// The kind of scope decides which pages `view` opens.
#[tokio::test]
async fn a_grant_on_one_service_opens_the_service_pages_only() {
    use forge_core::EntityKind::{Cluster, Environment, Project, Server, Service, Workspace};

    let f = fixture().await;
    let viewer = profile(&f.store, "Log viewer", vec![Action::View, Action::LogRead]).await;
    let deployer = profile(&f.store, "Deployer", vec![Action::View, Action::Deploy]).await;
    let logs_only = profile(&f.store, "Logs", vec![Action::LogRead]).await;

    // The profile, its scope, then: services, projects, infrastructure, jobs, logs.
    let cases = [
        (viewer, Service, [true, false, false, false, true]),
        (deployer, Service, [true, false, false, true, false]),
        (logs_only, Service, [false, false, false, false, true]),
        (viewer, Environment, [true, true, false, true, true]),
        (viewer, Project, [true, true, false, true, true]),
        (viewer, Cluster, [false, false, true, true, true]),
        (viewer, Server, [false, false, true, true, true]),
        (viewer, Workspace, [true, true, true, true, true]),
    ];

    for (i, (profile, kind, expected)) in cases.into_iter().enumerate() {
        let u = user(&f.store, &format!("u{i}")).await;
        let scope = EntityRef::new(kind, forge_core::ServiceId::new());
        assign(&f.store, profile, scope, direct(u)).await;

        let c = caps(&f, u).await;
        let got = [c.services_view, c.projects_view, c.infrastructure_view, c.jobs_view, c.logs_view];
        assert_eq!(got, expected, "case {i}, {kind:?}: {c:?}");
        assert_eq!(c.nodes_view, c.infrastructure_view, "no node is assigned to an environment");
        assert!(!c.approvals, "no connector and no request");
    }
}
