//! [`PolicyEngine`] as the forge-core [`AccessPolicy`] port. Each method
//! calls the engine's own; an engine error becomes `DomainError::Internal`
//! with its text, as the callers mapped it before.

use forge_core::permissions::{AccessPolicy, ProfileAssignment};
use forge_core::{Action, DomainError, DomainResult, GroupId, PermissionProfileId, ProfileAssignmentId, Role, UserId};

use crate::PolicyEngine;

impl AccessPolicy for PolicyEngine {
    fn role_actions(&self, role: Role) -> DomainResult<Vec<Action>> {
        Self::role_actions(self, role).map_err(DomainError::internal)
    }

    fn add_profile_revision(
        &self,
        profile: PermissionProfileId,
        revision: u32,
        actions: &[Action],
    ) -> DomainResult<()> {
        Self::add_profile_revision(self, profile, revision, actions).map_err(DomainError::internal)
    }

    fn link_assignment(&self, assignment: &ProfileAssignment, revision: u32) -> DomainResult<()> {
        Self::link_assignment(self, assignment, revision).map_err(DomainError::internal)
    }

    fn unlink_assignment(&self, id: ProfileAssignmentId) -> DomainResult<()> {
        Self::unlink_assignment(self, id).map_err(DomainError::internal)
    }

    fn set_memberships(&self, pairs: &[(GroupId, UserId)]) {
        Self::set_memberships(self, pairs);
    }

    fn add_member(&self, group: GroupId, user: UserId) {
        Self::add_member(self, group, user);
    }

    fn remove_member(&self, group: GroupId, user: UserId) {
        Self::remove_member(self, group, user);
    }

    fn drop_group(&self, group: GroupId) {
        Self::drop_group(self, group);
    }
}
