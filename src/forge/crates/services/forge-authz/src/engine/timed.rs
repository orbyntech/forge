//! Assignments that begin or end at a known time: an expiry (D-086) or an
//! access window (D-335).
//!
//! Only the links that grant something now are in the policy set. Every
//! decision first applies the changes whose time has come, so an expired
//! assignment or a closed window never grants, whatever the sweeper does.

use std::collections::{BTreeMap, HashMap};

use cedar_policy::{EntityUid, PolicyId, PolicySet, SlotId};
use forge_core::access_windows::{AccessTimes, ClosedAccess, OpenAccess};
use forge_core::permissions::Assignee;
use forge_core::{Action, AuthzContext, Principal, ProfileAssignmentId, ResourceRef, Timestamp};

use super::{AuthzError, PolicyEngine};
use crate::windows::Schedule;

/// The link of one assignment and when it grants.
#[derive(Debug, Clone)]
pub(super) struct TimedLink {
    pub(super) id: ProfileAssignmentId,
    pub(super) link: PolicyId,
    pub(super) template: PolicyId,
    pub(super) slots: HashMap<SlotId, EntityUid>,
    pub(super) who: Assignee,
    pub(super) expires_at: Option<Timestamp>,
    pub(super) schedule: Option<Schedule>,
}

/// Whether a link grants at some moment, and when that changes.
struct State {
    open: bool,
    turns_at: Option<Timestamp>,
}

impl TimedLink {
    fn at(&self, now: Timestamp) -> State {
        if self.expires_at.is_some_and(|e| e <= now) {
            return State { open: false, turns_at: None };
        }

        let Some(s) = &self.schedule else { return State { open: true, turns_at: self.expires_at } };
        let moment = s.at(now);
        let turn = moment.open.map(|o| o.until).or(moment.next.map(|o| o.from));

        State { open: moment.open.is_some(), turns_at: turn.into_iter().chain(self.expires_at).min() }
    }

    fn add_to(&self, set: &mut PolicySet) -> Result<(), AuthzError> {
        set.link(self.template.clone(), self.link.clone(), self.slots.clone())
            .map_err(|e| AuthzError::Policy(e.to_string()))
    }
}

/// Every timed link, and the next change of each in order.
#[derive(Debug, Default)]
pub(super) struct Timed {
    links: HashMap<ProfileAssignmentId, TimedLink>,
    turns: BTreeMap<(i64, String), ProfileAssignmentId>,
}

impl Timed {
    fn plan(&mut self, id: ProfileAssignmentId, at: Option<Timestamp>) {
        if let Some(at) = at {
            self.turns.insert((at.0, id.to_string()), id);
        }
    }

    pub(super) fn forget(&mut self, id: ProfileAssignmentId) {
        self.links.remove(&id);
        self.turns.retain(|_, x| *x != id);
    }

    /// The links whose time has come by `now`, taken out of the plan.
    fn due(&mut self, now: i64) -> Vec<TimedLink> {
        if self.turns.first_key_value().is_none_or(|((at, _), _)| *at > now) {
            return Vec::new();
        }

        let later = self.turns.split_off(&(now.saturating_add(1), String::new()));
        let due = std::mem::replace(&mut self.turns, later);

        due.into_values().filter_map(|id| self.links.get(&id).cloned()).collect()
    }
}

impl PolicyEngine {
    fn timed(&self) -> std::sync::MutexGuard<'_, Timed> {
        self.timed.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Adds a link, which may end or open by itself. Whoever links it again
    /// replaces it.
    pub(super) fn link_timed(&self, link: TimedLink) -> Result<(), AuthzError> {
        let mut timed = self.timed();
        let state = link.at(self.clock.now());
        timed.forget(link.id);
        self.apply(&link, state.open)?;
        timed.plan(link.id, state.turns_at);

        // One that never changes is standing access, not a timed link.
        if link.schedule.is_some() || link.expires_at.is_some() {
            timed.links.insert(link.id, link);
        }

        Ok(())
    }

    pub(super) fn forget_timed(&self, id: ProfileAssignmentId) {
        self.timed().forget(id);
    }

    /// Makes the policy set hold the link or not.
    fn apply(&self, link: &TimedLink, open: bool) -> Result<(), AuthzError> {
        let mut set = self.policies.write().unwrap_or_else(std::sync::PoisonError::into_inner);
        let _ = set.unlink(link.link.clone());

        if open { link.add_to(&mut set) } else { Ok(()) }
    }

    /// Applies every change up to `now`.
    pub(super) fn turn(&self, now: Timestamp) {
        let mut timed = self.timed();

        for link in timed.due(now.0) {
            let state = link.at(now);

            if let Err(e) = self.apply(&link, state.open) {
                // Without its link it grants nothing.
                tracing::error!(error = %e, assignment = %link.id, "a window could not be opened");
            }

            timed.plan(link.id, state.turns_at);
        }
    }

    /// The timed links that name `principal` or one of its groups.
    fn timed_of(&self, principal: &Principal) -> Vec<TimedLink> {
        let Principal::User(user) = principal;
        let groups = self.groups_of(*user);

        let names = |who: &Assignee| match who {
            Assignee::User(u) => u == user,
            Assignee::Group(g) => groups.contains(g),
        };

        self.timed().links.values().filter(|l| names(&l.who)).cloned().collect()
    }

    /// [`PolicyEngine::holds_over`] as it will be at `at`, if nobody changes
    /// an assignment until then.
    pub fn holds_over_at(
        &self,
        principal: &Principal,
        actions: &[Action],
        resource: &ResourceRef,
        at: Timestamp,
    ) -> Result<Vec<bool>, AuthzError> {
        if self.liveness.inactive(principal) {
            return Ok(vec![false; actions.len()]);
        }

        let mut then = self.policies.read().map_err(|_| AuthzError::Policy("lock poisoned".into()))?.clone();

        for link in self.timed_of(principal) {
            let _ = then.unlink(link.link.clone());

            if link.at(at).open {
                link.add_to(&mut then)?;
            }
        }

        let entities = self.entities_for(principal, &crate::uids::principal_uid(principal)?, resource)?;

        actions
            .iter()
            .map(|a| {
                let request = self.request_over(principal, *a, resource, AuthzContext { mfa: true })?;

                Ok(self.decide(&request, &then, &entities).allowed)
            })
            .collect()
    }

    /// When `principal`'s access to `resource` begins and ends, judged as if
    /// signed in with MFA.
    pub fn access_times(
        &self,
        principal: &Principal,
        action: Action,
        resource: &ResourceRef,
    ) -> Result<AccessTimes, AuthzError> {
        let now = self.clock.now();
        self.turn(now);

        if self.liveness.inactive(principal) {
            return Ok(AccessTimes::default());
        }

        let mine = self.timed_of(principal);
        let request = self.request(principal, action, resource, AuthzContext { mfa: true })?;
        let entities = self.entities_for(principal, &crate::uids::principal_uid(principal)?, resource)?;
        let mut rest = self.policies.read().map_err(|_| AuthzError::Policy("lock poisoned".into()))?.clone();

        for link in &mine {
            let _ = rest.unlink(link.link.clone());
        }

        let mut times =
            AccessTimes { standing: self.decide(&request, &rest, &entities).allowed, ..AccessTimes::default() };

        for link in &mine {
            link.add_to(&mut rest)?;
        }

        // An allowed request names every policy that allows it.
        let all = self.decide(&request, &rest, &entities);

        for link in mine {
            if !all.allowed || !all.reasons.contains(&link.link.to_string()) {
                continue;
            }

            let state = link.at(now);

            match (state.open, state.turns_at, &link.schedule) {
                (true, Some(ends_at), s) => {
                    times.open.push(OpenAccess {
                        assignment: link.id,
                        ends_at,
                        window: s.as_ref().map(|s| s.window().clone()),
                    });
                }
                (false, _, Some(s)) if link.expires_at.is_none_or(|e| e > now) => {
                    let moment = s.at(now);
                    times.closed.push(ClosedAccess {
                        assignment: link.id,
                        window: s.window().clone(),
                        closed_at: moment.closed_at,
                        next: moment.next,
                        text: s.describe(&moment),
                    });
                }
                _ => {}
            }
        }

        Ok(times)
    }
}
