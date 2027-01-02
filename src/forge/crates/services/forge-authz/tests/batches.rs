//! A batch of requests is decided like the same requests one at a time,
//! also when some resources do not resolve or do not fit the schema.
#![allow(clippy::unwrap_used, reason = "integration tests: unwrap is fine in test code (CLAUDE.md)")]

use std::sync::Arc;

use async_trait::async_trait;
use forge_authz::{CedarAuthorizer, PolicyEngine};
use forge_core::model::RoleBinding;
use forge_core::ports::{Authorizer, ResourceResolver};
use forge_core::*;

fn server(name: &str) -> EntityRef {
    EntityRef::new(EntityKind::Server, name)
}

/// Servers named `b…` sit in workspace `b`, the rest in `a`. `gone…` does
/// not resolve, and `odd…` resolves to a graph the schema refuses.
#[derive(Debug)]
struct ByName;

#[async_trait]
impl ResourceResolver for ByName {
    async fn resolve(&self, e: &EntityRef) -> DomainResult<ResourceRef> {
        if e.id.starts_with("gone") {
            return Err(DomainError::NotFound(e.to_string()));
        }

        let workspace = EntityRef::new(EntityKind::Workspace, if e.id.starts_with('b') { "b" } else { "a" });
        let mut r = ResourceRef::new(e.clone(), vec![workspace.clone()]);

        if e.id.starts_with("odd") {
            let own = EntityRef::new(EntityKind::Workspace, "odd");
            r.add_chain(&[workspace, own.clone()]);
            r.add_chain(&[own, server("child")]);
        }

        Ok(r)
    }
}

async fn check(names: &[&str], expected: &[bool]) {
    let engine = Arc::new(PolicyEngine::new().unwrap());
    let user = UserId::new();
    let scope = EntityRef::new(EntityKind::Workspace, "a");
    let binding =
        RoleBinding { id: RoleBindingId::new(), user_id: user, role: Role::Auditor, scope, created_at: Timestamp(0) };
    engine.link_binding(&binding).unwrap();
    let authz = CedarAuthorizer::new(engine, Arc::new(ByName));
    let requests: Vec<AccessRequest> = names
        .iter()
        .map(|n| AccessRequest::new(Principal::User(user), Action::View, server(n), AuthzContext::default()))
        .collect();
    let mut single = Vec::new();

    for r in &requests {
        single.push(authz.is_allowed(r).await);
    }

    assert_eq!(single, expected, "one at a time: {names:?}");
    assert_eq!(authz.is_allowed_many(&requests).await, expected, "as a batch: {names:?}");
}

#[tokio::test]
async fn a_row_that_does_not_resolve_is_denied_in_its_place() {
    check(&["a1", "gone1", "b1", "a2", "gone2"], &[true, false, false, true, false]).await;
    check(&["gone1", "a1"], &[false, true]).await;
    check(&["gone1", "gone2"], &[false, false]).await;
    check(&[], &[]).await;
}

#[tokio::test]
async fn a_row_the_schema_refuses_does_not_change_the_others() {
    check(&["a1", "odd1", "b1", "gone1", "a2"], &[true, false, false, false, true]).await;
}
