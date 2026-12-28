//! Access profiles and assignments (D-086).
//!
//! * `GET  /api/v1/access/catalog`: every action, whether it needs MFA and
//!   which built-in roles hold it.
//! * `GET  /api/v1/access/profiles`, `POST` (create, `access.manage`).
//! * `GET  /api/v1/access/profiles/{id}` with its revisions; `PUT` publishes a
//!   new revision (`?dry_run=true` returns the impact only); `DELETE`
//!   archives (its assignments stop granting at once).
//! * `POST /api/v1/access/profiles/{id}/duplicate`: an editable copy.
//! * `GET  /api/v1/access/assignments`, `POST` (assign to a user or a
//!   group), `DELETE /{id}`.
//! * `GET  /api/v1/access/groups`, `POST`; `PATCH`/`DELETE /{id}`;
//!   `PUT`/`DELETE /{id}/members/{user_id}` (#13).
//! * `GET  /api/v1/access/effective?user_id=&scope=`: every action, allowed
//!   or not, for one user at one scope, with the assignments behind it.
//!
//! Escalation guard: assigning a profile, or publishing a revision of a
//! profile that is assigned, needs every action of it on each affected
//! scope, held by the caller right now, with an MFA-verified session.
//! Removing an assignment never needs MFA. Adding a member to a group is
//! an assignment of everything the group holds, so it is guarded the same
//! way at every scope the group is assigned.

use forge_core::{Action, EntityKind, EntityRef, GroupId, PermissionProfileId};

use crate::auth::Caller;

mod assignments;
mod effective;
mod groups;
mod profiles;

pub use assignments::*;
pub use effective::*;
pub use groups::*;
pub use profiles::*;

use profiles::load;

/// Which of `actions` the caller does not hold over `scope` (the scope and
/// everything beneath it) right now, with their session's MFA state. The
/// escalation guard: a person can only hand out, or widen into, what they
/// hold. "Over" lets a server-only action such as `container.manage` be
/// granted at an environment or cluster by someone who holds it there (#13).
pub(crate) async fn missing(caller: &Caller, actions: &[Action], scope: &EntityRef) -> Vec<Action> {
    // No role holds `remote.break_glass`, so whoever hands out login grants
    // may hand it out too (D-336).
    let asked: Vec<Action> =
        actions.iter().map(|a| if *a == Action::RemoteBreakGlass { Action::RemoteGrant } else { *a }).collect();
    let held = caller.holds_over(&asked, scope).await;

    actions.iter().zip(held).filter(|(_, ok)| !ok).map(|(a, _)| *a).collect()
}

fn profile_ref(id: PermissionProfileId) -> EntityRef {
    // Profiles have no Cedar entity; audit names them under the platform.
    EntityRef::new(EntityKind::Platform, format!("profile:{id}"))
}

fn group_ref(id: GroupId) -> EntityRef {
    // Groups have no Cedar resource entity; audit names them under the platform.
    EntityRef::new(EntityKind::Platform, format!("group:{id}"))
}

fn names(actions: &[Action]) -> Vec<&'static str> {
    actions.iter().map(|a| a.as_str()).collect()
}
