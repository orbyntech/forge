//! Constructors for the entity references used most often in authorization
//! checks, so callers do not each define their own helper.

use crate::access::{EntityKind, EntityRef};
use crate::ids::{ClusterId, ServerId, WorkspaceId};

impl EntityRef {
    /// A node.
    #[must_use]
    pub fn server(id: ServerId) -> Self {
        Self::new(EntityKind::Server, id)
    }

    /// A workspace.
    #[must_use]
    pub fn workspace(id: WorkspaceId) -> Self {
        Self::new(EntityKind::Workspace, id)
    }

    /// A cluster.
    #[must_use]
    pub fn cluster(id: ClusterId) -> Self {
        Self::new(EntityKind::Cluster, id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_match_new() {
        let (s, w, c) = (ServerId::new(), WorkspaceId::new(), ClusterId::new());
        assert_eq!(EntityRef::server(s), EntityRef::new(EntityKind::Server, s));
        assert_eq!(EntityRef::workspace(w), EntityRef::new(EntityKind::Workspace, w));
        assert_eq!(EntityRef::cluster(c), EntityRef::new(EntityKind::Cluster, c));
    }
}
