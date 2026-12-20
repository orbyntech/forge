//! The tenancy area's state: users, tenants, workspaces, environments,
//! role bindings, projects, service accounts and tags.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_authz::PolicyEngine;
use forge_core::model::RoleBinding;
use forge_core::ports::RoleBindingRepository;
use forge_core::{DomainResult, RoleBindingId, UserId};
use forge_identity::IdentityService;
use tokio::sync::broadcast;

use crate::platform::Platform;
use crate::state::AppState;
use forge_remote::remote_sessions::RemoteSessions;

/// What the tenancy handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct TenancyState(Arc<TenancyArea>);

/// The tenancy area. Dereferences to the shared [`Platform`].
#[derive(Debug)]
pub struct TenancyArea {
    pub platform: Arc<Platform>,
    /// Creates accounts and ends a disabled account's sessions.
    pub identity: IdentityService,
    /// Kept in step with the role bindings.
    pub policy: Arc<PolicyEngine>,
    /// Users whose every open stream (events) must end now, e.g. a disabled
    /// service account. Cross-area: the event stream subscribes to it.
    pub signed_out: broadcast::Sender<UserId>,
    /// Cross-area: remote access, to end a disabled service account's
    /// terminal and exec sessions.
    pub remote_sessions: RemoteSessions,
    /// Last use of each session, and the caller's own sessions
    /// (`/me/sessions`). Cross-area: request authentication records into it.
    pub session_activity: Arc<forge_identity::session_activity::SessionActivityLog>,
    /// Person accounts: list, disable, enable, delete (`/users`).
    pub accounts: forge_identity::accounts::UserAccounts,
    /// Reading and changing environments.
    pub environments: forge_nodes::environments::Environments,
}

impl TenancyArea {
    /// Persists a role binding and links its Cedar template.
    pub async fn grant(&self, binding: &RoleBinding) -> DomainResult<()> {
        self.store.create_binding(binding).await?;
        self.policy.link_binding(binding).map_err(forge_core::DomainError::internal)
    }

    /// Unlinks the role bindings of a deleted account from the policy. A
    /// failure is logged: the account no longer exists to use them.
    pub fn forget_bindings(&self, bindings: &[RoleBinding]) {
        for b in bindings {
            if let Err(e) = self.policy.unlink_binding(&b.id.to_string()) {
                tracing::warn!(binding = %b.id, error = %e, "could not unlink a deleted user's role binding");
            }
        }
    }

    /// Deletes a role binding and unlinks it.
    pub async fn revoke(&self, id: RoleBindingId) -> DomainResult<()> {
        self.store.delete_binding(id).await?;
        self.policy.unlink_binding(&id.to_string()).map_err(forge_core::DomainError::internal)
    }
}

impl TenancyState {
    /// Wraps the area.
    pub fn new(area: TenancyArea) -> Self {
        Self(Arc::new(area))
    }
}

impl Deref for TenancyState {
    type Target = TenancyArea;

    fn deref(&self) -> &TenancyArea {
        &self.0
    }
}

impl Deref for TenancyArea {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for TenancyState {
    fn from_ref(state: &AppState) -> Self {
        state.tenancy.clone()
    }
}
