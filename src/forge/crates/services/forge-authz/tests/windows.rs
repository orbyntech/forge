//! Access windows (D-335): an assignment grants only in its hours.
#![allow(clippy::unwrap_used, reason = "integration tests: unwrap is fine in test code (CLAUDE.md)")]

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use forge_authz::PolicyEngine;
use forge_core::access_windows::{AccessWindow, Day};
use forge_core::permissions::ProfileAssignment;
use forge_core::*;

const HOUR: i64 = 3_600_000;
/// 2027-01-01 00:00 UTC, a Friday.
const MIDNIGHT: i64 = 1_798_761_600_000;

#[derive(Debug)]
struct At(AtomicI64);

impl Clock for At {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::SeqCst))
    }
}

struct Env {
    engine: PolicyEngine,
    clock: Arc<At>,
    profile: PermissionProfileId,
    user: UserId,
    node: ResourceRef,
}

fn env() -> Env {
    let clock = Arc::new(At(AtomicI64::new(MIDNIGHT)));
    let engine = PolicyEngine::with_clock(clock.clone()).unwrap();
    let profile = PermissionProfileId::new();
    engine.add_profile_revision(profile, 1, &[Action::TerminalOpen, Action::View]).unwrap();
    let workspace = EntityRef::workspace(WorkspaceId::new());

    Env {
        engine,
        clock,
        profile,
        user: UserId::new(),
        node: ResourceRef::new(EntityRef::server(ServerId::new()), vec![workspace]),
    }
}

impl Env {
    fn at(&self, minutes: i64) {
        self.clock.0.store(MIDNIGHT + minutes * 60_000, Ordering::SeqCst);
    }

    fn assign(&self, change: impl FnOnce(&mut ProfileAssignment)) -> ProfileAssignment {
        let mut a = ProfileAssignment {
            id: ProfileAssignmentId::new(),
            user_id: Some(self.user),
            group_id: None,
            profile_id: self.profile,
            scope: self.node.entity.clone(),
            expires_at: None,
            window: None,
            created_by: "test".into(),
            created_at: Timestamp(0),
        };
        change(&mut a);
        self.engine.link_assignment(&a, 1).unwrap();

        a
    }

    fn allowed(&self) -> bool {
        let who = Principal::User(self.user);

        self.engine
            .evaluate(&who, Action::TerminalOpen, &self.node, AuthzContext { mfa: true })
            .is_ok_and(|d| d.allowed)
    }

    fn times(&self) -> forge_core::access_windows::AccessTimes {
        self.engine.access_times(&Principal::User(self.user), Action::TerminalOpen, &self.node).unwrap()
    }
}

/// Every day from 01:00 to 03:00 UTC.
fn nightly() -> AccessWindow {
    AccessWindow {
        name: "Night maintenance".into(),
        days: Day::ALL.to_vec(),
        start: "01:00".parse().unwrap(),
        end: "03:00".parse().unwrap(),
        zone: "UTC".into(),
        first_day: None,
        last_day: None,
        finish_minutes: 15,
        reason_required: true,
        skip_approval: false,
    }
}

#[test]
fn it_grants_night_after_night_and_never_between() {
    let e = env();
    e.assign(|a| a.window = Some(nightly()));

    for day in 0..3 {
        let m = day * 1_440;

        for (minute, expected) in [(0, false), (59, false), (60, true), (179, true), (180, false), (1_000, false)] {
            e.at(m + minute);
            assert_eq!(e.allowed(), expected, "day {day}, minute {minute}");
        }
    }

    // Nobody asked for a week.
    e.at(9 * 1_440 + 61);
    assert!(e.allowed());
}

#[test]
fn a_window_does_not_limit_other_access() {
    let e = env();
    e.assign(|a| a.window = Some(nightly()));
    let standing = e.assign(|_| {});
    assert!(e.allowed() && e.times().standing);

    e.at(120);
    let t = e.times();
    assert!(t.ends().is_none() && !t.reason_required(), "the standing access has no end: {t:?}");
    assert_eq!(t.open.len(), 1);

    e.engine.unlink_assignment(standing.id).unwrap();
    let t = e.times();
    assert_eq!((t.ends().unwrap().ends_at.0, t.reason_required()), (MIDNIGHT + 3 * HOUR, true));
}

#[test]
fn only_a_closed_window_lets_a_command_finish() {
    let e = env();
    let a = e.assign(|a| a.window = Some(nightly()));
    e.at(181);
    let t = e.times();
    assert_eq!(t.finish_by().unwrap().0, MIDNIGHT + 3 * HOUR + 15 * 60_000);
    assert!(t.closed[0].text.contains("01:00–03:00") && t.closed[0].next.is_some(), "{}", t.closed[0].text);

    e.engine.unlink_assignment(a.id).unwrap();
    assert!(e.times().finish_by().is_none(), "access that was taken away ends at once");
    e.at(120);
    assert!(!e.allowed(), "and does not come back with the next opening");
}

#[test]
fn an_expiry_ends_a_window_for_good() {
    let e = env();
    e.assign(|a| {
        a.window = Some(nightly());
        a.expires_at = Some(Timestamp(MIDNIGHT + 2 * HOUR));
    });
    e.at(90);
    assert_eq!(e.times().ends().unwrap().ends_at.0, MIDNIGHT + 2 * HOUR);
    e.at(121);
    assert!(!e.allowed() && e.times().closed.is_empty());
    e.at(1_440 + 90);
    assert!(!e.allowed());
}

#[test]
fn a_window_of_a_group_is_for_its_members() {
    let e = env();
    let group = GroupId::new();
    e.assign(|a| {
        (a.user_id, a.group_id) = (None, Some(group));
        a.window = Some(nightly());
    });
    e.at(120);
    assert!(!e.allowed());
    e.engine.add_member(group, e.user);
    assert!(e.allowed());
    assert_eq!(e.times().open.len(), 1);
}

#[test]
fn a_window_that_cannot_be_read_gives_nothing() {
    let e = env();
    let a = ProfileAssignment {
        window: Some(AccessWindow { zone: "Mars/Olympus".into(), ..nightly() }),
        id: ProfileAssignmentId::new(),
        ..e.assign(|a| a.expires_at = Some(Timestamp(1)))
    };

    assert!(e.engine.link_assignment(&a, 1).is_err());
    assert!(!e.allowed());
}
