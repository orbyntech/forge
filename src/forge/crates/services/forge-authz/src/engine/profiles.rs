//! Access profiles in the engine (D-086): role action lists, one template
//! per profile revision and one link per assignment.

use std::collections::HashMap;

use cedar_policy::{PolicyId, PolicySet, SlotId, Template, ValidationMode, Validator};
use forge_core::permissions::{Assignee, ProfileAssignment};
use forge_core::{Action, PermissionProfileId, Principal, ProfileAssignmentId};

use super::timed::TimedLink;
use super::{AuthzError, NAMESPACE, PolicyEngine};
use crate::uids::{action_group_uid, action_uid, entity_uid, group_uid, principal_uid};
use crate::windows::Schedule;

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

        let Some(assignee) = assignment.assignee() else {
            return Err(AuthzError::Policy("an assignment names exactly one user or group".into()));
        };

        let who = match assignee {
            Assignee::User(u) => principal_uid(&Principal::User(u))?,
            Assignee::Group(g) => group_uid(g)?,
        };

        let slots = HashMap::from([(SlotId::principal(), who), (SlotId::resource(), entity_uid(&assignment.scope)?)]);

        let timed = TimedLink {
            id: assignment.id,
            link: link_id,
            template,
            slots,
            who: assignee,
            expires_at: assignment.expires_at,
            // A window that cannot be read must not become access without
            // one: the assignment is refused.
            schedule: assignment
                .window
                .as_ref()
                .map(Schedule::new)
                .transpose()
                .map_err(|e| AuthzError::Policy(e.to_string()))?,
        };

        self.link_timed(timed)
    }

    /// Removes an assignment's link. Unknown ids are ignored (idempotent).
    pub fn unlink_assignment(&self, id: ProfileAssignmentId) -> Result<(), AuthzError> {
        self.forget_timed(id);
        let mut set = self.policies.write().map_err(|_| AuthzError::Policy("lock poisoned".into()))?;
        let _ = set.unlink(Self::assignment_link_id(id));

        Ok(())
    }
}
