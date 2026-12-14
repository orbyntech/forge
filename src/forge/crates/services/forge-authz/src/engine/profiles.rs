//! Access profiles in the engine (D-086): role action lists, one template
//! per profile revision, one link per assignment, and assignment expiry.

use std::collections::HashMap;

use cedar_policy::{PolicyId, PolicySet, SlotId, Template, ValidationMode, Validator};
use forge_core::permissions::{Assignee, ProfileAssignment};
use forge_core::{Action, PermissionProfileId, Principal, ProfileAssignmentId};

use super::{AuthzError, NAMESPACE, PolicyEngine};
use crate::uids::{action_group_uid, action_uid, entity_uid, group_uid, principal_uid};

impl PolicyEngine {
    /// The actions a built-in role grants, read from the schema's action
    /// groups (`action "x" in ["role:…"]`), so built-in profiles always match
    /// the roles exactly. Sorted by name.
    pub fn role_actions(&self, role: forge_core::Role) -> Result<Vec<Action>, AuthzError> {
        let entities = self.schema.action_entities().map_err(|e| AuthzError::Schema(e.to_string()))?;
        let group = action_group_uid(role.as_str())?;
        let mut out = Vec::new();

        for a in Action::ALL {
            let uid = action_uid(a)?;
            let in_group = entities.ancestors(&uid).is_some_and(|mut it| it.any(|g| *g == group));
            if in_group {
                out.push(a);
            }
        }

        out.sort_by_key(|a| a.as_str());

        Ok(out)
    }

    /// Template id of one profile revision.
    fn profile_template_id(profile: PermissionProfileId, revision: u32) -> PolicyId {
        PolicyId::new(format!("profile:{profile}:r{revision}"))
    }

    /// Link id of one assignment.
    fn assignment_link_id(id: ProfileAssignmentId) -> PolicyId {
        PolicyId::new(format!("assign:{id}"))
    }

    /// Adds the template for one profile revision (D-086): `permit` for the
    /// linked principal, these actions, and the linked scope and everything
    /// below it. Built as Cedar's JSON policy form from [`Action`] values
    /// only; no name, description or other user text reaches it. Adding a
    /// revision that is already there is a no-op.
    pub fn add_profile_revision(
        &self,
        profile: PermissionProfileId,
        revision: u32,
        actions: &[Action],
    ) -> Result<(), AuthzError> {
        if actions.is_empty() {
            return Err(AuthzError::Policy("a profile needs at least one action".into()));
        }

        let id = Self::profile_template_id(profile, revision);
        let entities: Vec<serde_json::Value> = actions
            .iter()
            .map(|a| serde_json::json!({ "type": format!("{NAMESPACE}::Action"), "id": a.as_str() }))
            .collect();
        let est = serde_json::json!({
            "effect": "permit",
            "principal": { "op": "in", "slot": "?principal" },
            "action": { "op": "in", "entities": entities },
            "resource": { "op": "in", "slot": "?resource" },
            "conditions": []
        });
        let template = Template::from_json(Some(id.clone()), est).map_err(|e| AuthzError::Policy(e.to_string()))?;
        let mut set = self.policies.write().map_err(|_| AuthzError::Policy("lock poisoned".into()))?;
        if set.template(&id).is_some() {
            return Ok(());
        }

        let mut probe = PolicySet::new();
        probe.add_template(template.clone()).map_err(|e| AuthzError::Policy(e.to_string()))?;
        let result = Validator::new(self.schema.clone()).validate(&probe, ValidationMode::Strict);
        if !result.validation_passed() {
            let msgs: Vec<String> = result.validation_errors().map(ToString::to_string).collect();
            return Err(AuthzError::Validation(msgs.join("; ")));
        }

        set.add_template(template).map_err(|e| AuthzError::Policy(e.to_string()))
    }

    /// Links `assignment` to its profile's revision `revision` (added with
    /// [`Self::add_profile_revision`]). Replaces an earlier link of the same
    /// assignment, so publishing a revision moves every assignment over.
    pub fn link_assignment(&self, assignment: &ProfileAssignment, revision: u32) -> Result<(), AuthzError> {
        let template = Self::profile_template_id(assignment.profile_id, revision);
        let link_id = Self::assignment_link_id(assignment.id);

        let who = match assignment.assignee() {
            Some(Assignee::User(u)) => principal_uid(&Principal::User(u))?,
            Some(Assignee::Group(g)) => group_uid(g)?,
            None => return Err(AuthzError::Policy("an assignment names exactly one user or group".into())),
        };

        let vals = HashMap::from([(SlotId::principal(), who), (SlotId::resource(), entity_uid(&assignment.scope)?)]);

        if assignment.expires_at.is_some_and(|e| e <= self.clock.now()) {
            return self.unlink_assignment(assignment.id);
        }

        {
            let mut set = self.policies.write().map_err(|_| AuthzError::Policy("lock poisoned".into()))?;
            let _ = set.unlink(link_id.clone());
            set.link(template, link_id, vals).map_err(|e| AuthzError::Policy(e.to_string()))?;
        }

        if let Some(at) = assignment.expires_at {
            let mut ex = self.expiries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            ex.retain(|_, id| *id != assignment.id);
            ex.insert((at.0, assignment.id.to_string()), assignment.id);
        }

        Ok(())
    }

    /// Unlinks every assignment whose expiry is at or before `now`.
    pub(super) fn drop_expired(&self, now: i64) {
        let due: Vec<ProfileAssignmentId> = {
            let mut ex = self.expiries.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            let Some((&(first, _), _)) = ex.first_key_value() else { return };
            if first > now {
                return;
            }

            let later = ex.split_off(&(now.saturating_add(1), String::new()));
            let due = std::mem::replace(&mut *ex, later);
            due.into_values().collect()
        };

        let mut set = self.policies.write().unwrap_or_else(std::sync::PoisonError::into_inner);

        for id in due {
            let _ = set.unlink(Self::assignment_link_id(id));
        }
    }

    /// Removes an assignment's link. Unknown ids are ignored (idempotent).
    pub fn unlink_assignment(&self, id: ProfileAssignmentId) -> Result<(), AuthzError> {
        self.expiries.lock().unwrap_or_else(std::sync::PoisonError::into_inner).retain(|_, x| *x != id);
        let mut set = self.policies.write().map_err(|_| AuthzError::Policy("lock poisoned".into()))?;
        let _ = set.unlink(Self::assignment_link_id(id));

        Ok(())
    }
}
