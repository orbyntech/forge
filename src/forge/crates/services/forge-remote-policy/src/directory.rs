//! Names of people, groups and places, for lists people read.

use std::collections::HashMap;
use std::sync::Arc;

use forge_core::login_grants::Grantee;
use forge_core::permissions::{Group, PermissionRepository};
use forge_core::ports::{ClusterRepository, ServerRepository, TenancyRepository, UserRepository};
use forge_core::{DomainError, DomainResult, EntityKind, EntityRef, GroupId, ServerId, UserId};

/// Where the names come from.
#[derive(Debug)]
pub struct Directory {
    pub users: Arc<dyn UserRepository>,
    pub groups: Arc<dyn PermissionRepository>,
    pub servers: Arc<dyn ServerRepository>,
    pub clusters: Arc<dyn ClusterRepository>,
    pub tenancy: Arc<dyn TenancyRepository>,
}

/// The names as they were when read.
#[derive(Debug, Clone, Default)]
pub struct Names {
    places: HashMap<EntityRef, String>,
    groups: HashMap<String, String>,
}

impl Directory {
    /// The person or service account with this id, user name or e-mail.
    pub async fn find_user(&self, text: &str) -> DomainResult<UserId> {
        let text = text.trim();

        if let Ok(id) = text.parse::<UserId>() {
            return Ok(self.users.get_user(id).await?.id);
        }

        let name = text.to_lowercase();
        let found = match self.users.find_user_by_username(&name).await? {
            Some(u) => Some(u),
            None => self.users.find_user_by_email(&name).await?,
        };

        found.map(|u| u.id).ok_or_else(|| DomainError::NotFound(format!("user `{text}`")))
    }

    /// The access group with this id or name.
    pub async fn find_group(&self, text: &str) -> DomainResult<GroupId> {
        let text = text.trim();
        let is = |g: &Group| g.id.to_string() == text || g.name.eq_ignore_ascii_case(text);
        let found = self.groups.list_groups().await?.into_iter().find(is);

        found.map(|g| g.id).ok_or_else(|| DomainError::NotFound(format!("group `{text}`")))
    }

    pub async fn names(&self) -> DomainResult<Names> {
        let mut n = Names::default();

        for u in self.users.list_users().await? {
            let name = u.username.or(u.email).unwrap_or(u.display_name);
            n.places.insert(EntityRef::new(EntityKind::User, u.id), name);
        }

        for g in self.groups.list_groups().await? {
            n.groups.insert(g.id.to_string(), g.name);
        }

        for s in self.servers.list_servers(None).await? {
            n.places.insert(EntityRef::server(s.id), s.display_name.unwrap_or(s.hostname));
        }

        for w in self.tenancy.list_workspaces().await? {
            for c in self.clusters.list_clusters(w.id).await? {
                n.places.insert(EntityRef::new(EntityKind::Cluster, c.id), c.name);
            }

            for e in self.tenancy.list_environments(w.id, None).await? {
                n.places.insert(EntityRef::new(EntityKind::Environment, e.id), e.name);
            }

            n.places.insert(EntityRef::workspace(w.id), w.name);
        }

        Ok(n)
    }
}

impl Names {
    /// The name of a place; its id when it is gone.
    #[must_use]
    pub fn place(&self, r: &EntityRef) -> String {
        self.places.get(r).cloned().unwrap_or_else(|| r.id.clone())
    }

    #[must_use]
    pub fn user(&self, id: UserId) -> String {
        self.place(&EntityRef::new(EntityKind::User, id))
    }

    #[must_use]
    pub fn server(&self, id: ServerId) -> String {
        self.place(&EntityRef::server(id))
    }

    #[must_use]
    pub fn grantee(&self, g: Grantee) -> String {
        match g {
            Grantee::User(u) => self.user(u),
            Grantee::Group(x) => self.groups.get(&x.to_string()).cloned().unwrap_or_else(|| x.to_string()),
        }
    }
}
