//! Cedar entity uids for Forge's principals, entities, groups and actions.

use std::str::FromStr;

use cedar_policy::{EntityId, EntityTypeName, EntityUid, PolicyId};
use forge_core::{Action, EntityKind, EntityRef, GroupId, Principal};

use crate::engine::{AuthzError, NAMESPACE};

pub(crate) fn annotated_id(annotation: Option<&str>) -> Result<PolicyId, AuthzError> {
    annotation
        .map(PolicyId::new)
        .ok_or_else(|| AuthzError::Policy("every policy and template needs an @id annotation".into()))
}

pub(crate) fn uid(type_name: &str, id: &str) -> Result<EntityUid, AuthzError> {
    let t = EntityTypeName::from_str(&format!("{NAMESPACE}::{type_name}"))
        .map_err(|e| AuthzError::Request(e.to_string()))?;
    Ok(EntityUid::from_type_name_and_id(t, EntityId::new(id)))
}

pub(crate) fn entity_uid(e: &EntityRef) -> Result<EntityUid, AuthzError> {
    uid(e.kind.cedar_type(), &e.id)
}

pub(crate) fn principal_uid(p: &Principal) -> Result<EntityUid, AuthzError> {
    match p {
        Principal::User(id) => uid(EntityKind::User.cedar_type(), &id.to_string()),
    }
}

pub(crate) fn group_uid(g: GroupId) -> Result<EntityUid, AuthzError> {
    uid("Group", &g.to_string())
}

pub(crate) fn action_uid(a: Action) -> Result<EntityUid, AuthzError> {
    uid("Action", a.as_str())
}

pub(crate) fn action_group_uid(role: &str) -> Result<EntityUid, AuthzError> {
    uid("Action", &format!("role:{role}"))
}
