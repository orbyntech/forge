//! Who is acting: a user or a temporary SFTP grant.

use forge_core::{AccessRequest, Action, AuthzContext, EntityKind, EntityRef, Principal, ServerId};

/// Who is acting.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Actor {
    /// A signed-in user or API key.
    User { principal: Principal, ctx: AuthzContext },
    /// Temporary SFTP access, acting with its creator's rights (narrowed by
    /// the grant, re-checked on every operation).
    Grant { grant: Box<forge_core::files::FileGrant>, creator: Principal },
}

impl Actor {
    /// A signed-in user or API key acting in `ctx`.
    #[must_use]
    pub fn user(principal: Principal, ctx: AuthzContext) -> Self {
        Self::User { principal, ctx }
    }

    /// Stable key: owner of upload sessions and searches, audit actor.
    #[must_use]
    pub fn key(&self) -> String {
        match self {
            Self::User { principal, .. } => principal.to_string(),
            Self::Grant { grant, .. } => format!("grant:{}", grant.id),
        }
    }

    pub(crate) fn request(&self, action: Action, server: ServerId) -> AccessRequest {
        match self {
            Self::User { principal, ctx } => {
                AccessRequest::new(principal.clone(), action, EntityRef::new(EntityKind::Server, server), *ctx)
            }
            // The grant was issued with a recent MFA check by its creator,
            // who must still hold the rights it uses.
            Self::Grant { creator, .. } => AccessRequest::new(
                creator.clone(),
                action,
                EntityRef::new(EntityKind::Server, server),
                AuthzContext { mfa: true },
            ),
        }
    }
}
