//! Principal liveness (D-284): a disabled or deleted user, and a service
//! account whose owner is one, is denied every action whatever it holds.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "integration tests: unwrap and expect are fine in test code (CLAUDE.md)"
)]

use forge_authz::{Decision, INACTIVE_GUARD, PolicyEngine};
use forge_core::model::RoleBinding;
use forge_core::permissions::PrincipalLiveness;
use forge_core::*;

fn admin(e: &PolicyEngine, user: UserId) {
    let binding = RoleBinding {
        id: RoleBindingId::new(),
        user_id: user,
        role: Role::PlatformAdmin,
        scope: EntityRef::platform(),
        created_at: Timestamp(0),
    };
    e.link_binding(&binding).unwrap();
}

fn server() -> ResourceRef {
    let ws = EntityRef::new(EntityKind::Workspace, "01900000-0000-7000-8000-0000000000aa");
    ResourceRef::new(EntityRef::new(EntityKind::Server, "01900000-0000-7000-8000-0000000000d1"), vec![ws])
}

fn decision(e: &PolicyEngine, user: UserId) -> Decision {
    e.evaluate(&Principal::User(user), Action::View, &server(), AuthzContext { mfa: true }).unwrap()
}

#[test]
fn a_disabled_user_is_denied_everything_until_enabled() {
    let e = PolicyEngine::new().unwrap();
    let user = UserId::new();
    admin(&e, user);
    let me = Principal::User(user);
    let ctx = AuthzContext { mfa: true };
    assert!(decision(&e, user).allowed);

    e.deactivate(user);
    let d = decision(&e, user);
    assert!(!d.allowed);
    assert_eq!(d.reasons, [INACTIVE_GUARD]);
    assert!(e.is_inactive(user));
    let many = e.evaluate_many(&me, Action::View, &[server(), server()], ctx).unwrap();
    assert!(many.iter().all(|d| !d.allowed), "batch checks too");
    assert!(!e.holds_over(&me, Action::View, &server(), ctx).unwrap().allowed, "grant checks too");

    e.reactivate(user);
    assert!(decision(&e, user).allowed);
}

#[test]
fn a_service_account_stops_with_its_owner() {
    let e = PolicyEngine::new().unwrap();
    let (owner, account, other) = (UserId::new(), UserId::new(), UserId::new());
    admin(&e, account);
    admin(&e, other);
    e.set_owner(account, owner);
    assert!(decision(&e, account).allowed);

    e.deactivate(owner);
    assert!(!decision(&e, account).allowed, "the owner is disabled");
    assert!(decision(&e, other).allowed, "nobody else is affected");

    e.reactivate(owner);
    assert!(decision(&e, account).allowed);
}

#[test]
fn start_up_loads_the_whole_picture() {
    let e = PolicyEngine::new().unwrap();
    let (disabled, owner, account) = (UserId::new(), UserId::new(), UserId::new());
    admin(&e, disabled);
    admin(&e, account);

    e.load_liveness(&[disabled, owner], &[(account, owner)]);
    assert!(!decision(&e, disabled).allowed);
    assert!(!decision(&e, account).allowed, "owned by a disabled user");

    e.load_liveness(&[], &[(account, owner)]);
    assert!(decision(&e, disabled).allowed, "replaced, not merged");
    assert!(decision(&e, account).allowed);
}
