//! The access area's state: access profiles, assignments, user groups and
//! the console capabilities they grant.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_authz::PolicyEngine;
use forge_core::Clock;
use forge_core::ports::{Authorizer, ResourceResolver};
use forge_store::Store;

use crate::state::AppState;

/// What the access handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct AccessState(Arc<Access>);

/// The access area: the policy engine its changes keep in step with the
/// store, and the lock that serialises those changes.
#[derive(Debug)]
pub struct Access {
    /// Store access ends when the area moves into `forge-identity` (S5).
    pub store: Store,
    pub policy: Arc<PolicyEngine>,
    pub clock: Arc<dyn Clock>,
    pub authz: Arc<dyn Authorizer>,
    /// Finds where a scope sits in the tenancy tree.
    pub resolver: Arc<dyn ResourceResolver>,
    /// Serializes assigning, publishing and archiving access profiles, so an
    /// assignment never stays linked to a revision or profile that changed
    /// under it (D-086).
    pub access_lock: tokio::sync::Mutex<()>,
}

/// The handles the access area shares with the rest of the server.
#[derive(Debug)]
pub struct AccessHandles {
    pub store: Store,
    pub policy: Arc<PolicyEngine>,
    pub clock: Arc<dyn Clock>,
    pub authz: Arc<dyn Authorizer>,
}

impl AccessState {
    /// Builds the area from its shared handles.
    pub fn new(h: AccessHandles) -> Self {
        Self(Arc::new(Access {
            resolver: Arc::new(h.store.clone()),
            store: h.store,
            policy: h.policy,
            clock: h.clock,
            authz: h.authz,
            access_lock: tokio::sync::Mutex::new(()),
        }))
    }
}

impl Access {
    /// What the `crate::access` functions read.
    pub fn deps(&self) -> crate::access::Deps<'_> {
        crate::access::Deps { store: &self.store, policy: &self.policy, clock: self.clock.as_ref() }
    }
}

impl Deref for AccessState {
    type Target = Access;

    fn deref(&self) -> &Access {
        &self.0
    }
}

impl FromRef<AppState> for AccessState {
    fn from_ref(state: &AppState) -> Self {
        state.access.clone()
    }
}
