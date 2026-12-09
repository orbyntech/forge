//! The access area's state: access profiles, assignments, user groups and
//! the console capabilities they grant.

use std::ops::Deref;
use std::sync::Arc;

use axum::extract::FromRef;
use forge_authz::PolicyEngine;
use forge_core::ports::{Authorizer, ResourceResolver};

use crate::platform::Platform;
use crate::state::AppState;

/// What the access handlers reach. Cheap to clone.
#[derive(Debug, Clone)]
pub struct AccessState(Arc<Access>);

/// The access area: the policy engine its changes keep in step with the
/// store, and the lock that serialises those changes. Dereferences to the
/// shared [`Platform`], whose store access ends when the area moves into
/// `forge-identity` (S5).
#[derive(Debug)]
pub struct Access {
    pub platform: Arc<Platform>,
    pub policy: Arc<PolicyEngine>,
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
    pub platform: Arc<Platform>,
    pub policy: Arc<PolicyEngine>,
    pub authz: Arc<dyn Authorizer>,
}

impl AccessState {
    /// Builds the area from its shared handles.
    pub fn new(h: AccessHandles) -> Self {
        Self(Arc::new(Access {
            resolver: Arc::new(h.platform.store.clone()),
            platform: h.platform,
            policy: h.policy,
            authz: h.authz,
            access_lock: tokio::sync::Mutex::new(()),
        }))
    }
}

impl Access {
    /// What the `forge_identity::access` functions read.
    pub fn deps(&self) -> forge_identity::access::Deps<'_> {
        forge_identity::access::Deps { store: &self.store, policy: self.policy.as_ref(), clock: self.clock.as_ref() }
    }
}

impl Deref for AccessState {
    type Target = Access;

    fn deref(&self) -> &Access {
        &self.0
    }
}

impl Deref for Access {
    type Target = Platform;

    fn deref(&self) -> &Platform {
        &self.platform
    }
}

impl FromRef<AppState> for AccessState {
    fn from_ref(state: &AppState) -> Self {
        state.access.clone()
    }
}
