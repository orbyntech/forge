#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests: unwrap and expect are fine in test code (CLAUDE.md)"
)]

//! `ConsoleAccess`: the audit log entry follows `audit.read` on the
//! platform or on the workspace's audit log, and says which.

use async_trait::async_trait;
use forge_core::model::RoleBinding;
use forge_core::permissions::{AccessPolicy, ProfileAssignment};
use forge_core::ports::{Authorizer, RoleBindingRepository};
use forge_core::{
    AccessRequest, Action, DomainError, DomainResult, EntityKind, EntityRef, GroupId, PermissionProfileId,
    ProfileAssignmentId, RoleBindingId, UserId, WorkspaceId,
};
use forge_identity::console_access::ConsoleAccess;

/// No role bindings: only the exact probes decide.
#[derive(Debug)]
struct NoBindings;

#[async_trait]
impl RoleBindingRepository for NoBindings {
    async fn create_binding(&self, _: &RoleBinding) -> DomainResult<()> {
        Ok(())
    }

    async fn delete_binding(&self, _: RoleBindingId) -> DomainResult<()> {
        Ok(())
    }

    async fn list_bindings(&self) -> DomainResult<Vec<RoleBinding>> {
        Ok(Vec::new())
    }

    async fn list_bindings_for_user(&self, _: UserId) -> DomainResult<Vec<RoleBinding>> {
        Ok(Vec::new())
    }
}

#[derive(Debug)]
struct NoPolicy;

impl AccessPolicy for NoPolicy {
    fn role_actions(&self, _: forge_core::Role) -> DomainResult<Vec<Action>> {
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

/// Allows `audit.read` on exactly the listed resources, nothing else.
#[derive(Debug)]
struct AuditReadOn(Vec<EntityRef>);

#[async_trait]
impl Authorizer for AuditReadOn {
    async fn authorize(&self, r: &AccessRequest) -> DomainResult<()> {
        if r.action == Action::AuditRead && self.0.contains(&r.resource) {
            return Ok(());
        }

        Err(DomainError::Denied("no".into()))
    }
}

async fn audit_caps(allowed: Vec<EntityRef>, ws: WorkspaceId) -> (bool, bool) {
    let authz = AuditReadOn(allowed);
    let dir = tempfile::tempdir().unwrap();
    let store = forge_store::Store::open_sqlite(&dir.path().join("c.db")).await.unwrap();
    let access = ConsoleAccess {
        bindings: &NoBindings,
        permissions: &store,
        policy: &NoPolicy,
        authz: &authz,
        servers: &store,
        connectors: &store,
        approvals: &store,
        requests: &store,
    };
    let caps = access.for_user(UserId::new(), ws, forge_core::Timestamp(1)).await.unwrap();

    (caps.audit_view, caps.audit_platform)
}

#[tokio::test]
async fn platform_audit_read_opens_the_whole_log() {
    let ws = WorkspaceId::new();
    assert_eq!(audit_caps(vec![EntityRef::platform()], ws).await, (true, true));
}

#[tokio::test]
async fn workspace_audit_read_opens_the_workspace_view_only() {
    let ws = WorkspaceId::new();
    let own = EntityRef::new(EntityKind::AuditLog, ws);
    assert_eq!(audit_caps(vec![own], ws).await, (true, false));
}

#[tokio::test]
async fn another_workspace_or_nothing_hides_the_audit_log() {
    let ws = WorkspaceId::new();
    let other = EntityRef::new(EntityKind::AuditLog, WorkspaceId::new());
    assert_eq!(audit_caps(vec![other], ws).await, (false, false));
    assert_eq!(audit_caps(Vec::new(), ws).await, (false, false));
}
