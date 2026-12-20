//! Principal liveness (D-284): disabled or deleted users, and service
//! accounts whose owner is one of them, never pass a check. The engine asks
//! [`Liveness::inactive`] before evaluating any policy, so the denial holds
//! at every enforcement point (API, job runner, agent hub, plugin host, SFTP
//! grants) with no query per decision.

use std::collections::{HashMap, HashSet};
use std::sync::RwLock;

use forge_core::permissions::PrincipalLiveness;
use forge_core::{Principal, UserId};

use crate::PolicyEngine;

/// Policy id reported as the reason of a liveness denial.
pub const INACTIVE_GUARD: &str = "guard:principal-inactive";

/// The disabled users and the owner of each service account.
#[derive(Debug, Default)]
pub(crate) struct Liveness {
    state: RwLock<State>,
}

#[derive(Debug, Default)]
struct State {
    /// Disabled or deleted users.
    inactive: HashSet<UserId>,
    /// Service account → its owner.
    owners: HashMap<UserId, UserId>,
}

impl Liveness {
    /// Whether `principal` is inactive. A poisoned lock still answers from
    /// the data it holds, so the check never fails open.
    pub(crate) fn inactive(&self, principal: &Principal) -> bool {
        let Principal::User(user) = principal;

        self.is_inactive(*user)
    }

    fn is_inactive(&self, user: UserId) -> bool {
        let s = self.state.read().unwrap_or_else(std::sync::PoisonError::into_inner);

        s.inactive.contains(&user) || s.owners.get(&user).is_some_and(|o| s.inactive.contains(o))
    }

    fn write(&self) -> std::sync::RwLockWriteGuard<'_, State> {
        self.state.write().unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

impl PrincipalLiveness for PolicyEngine {
    fn load_liveness(&self, disabled: &[UserId], owners: &[(UserId, UserId)]) {
        let mut s = self.liveness().write();
        s.inactive = disabled.iter().copied().collect();
        s.owners = owners.iter().copied().collect();
    }

    fn deactivate(&self, user: UserId) {
        self.liveness().write().inactive.insert(user);
    }

    fn reactivate(&self, user: UserId) {
        self.liveness().write().inactive.remove(&user);
    }

    fn set_owner(&self, account: UserId, owner: UserId) {
        self.liveness().write().owners.insert(account, owner);
    }

    fn is_inactive(&self, user: UserId) -> bool {
        self.liveness().is_inactive(user)
    }
}
