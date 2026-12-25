use forge_core::node_jobs::AppliedBy;

use super::*;

fn at(day: i64, h: i64, m: i64) -> i64 {
    // 2026-11-16 is a Monday.
    let monday = 1_794_787_200_000_i64;
    monday + day * 86_400_000 + h * 3_600_000 + m * 60_000
}

#[test]
fn windows_follow_days_and_midnight() {
    let w = AutoUpdate {
        start: "02:00".into(),
        end: "05:00".into(),
        days: vec!["tue".into()],
        batch: 1,
        ..AutoUpdate::default()
    };
    assert!(w.validate().is_ok());
    assert!(w.in_window(at(1, 3, 0)), "Tuesday 03:00");
    assert!(!w.in_window(at(0, 3, 0)), "Monday");
    assert!(!w.in_window(at(1, 5, 0)), "end is exclusive");
    let night = AutoUpdate {
        start: "23:00".into(),
        end: "01:00".into(),
        days: vec!["sat".into()],
        batch: 1,
        ..AutoUpdate::default()
    };
    assert!(night.in_window(at(5, 23, 30)), "Saturday 23:30");
    assert!(night.in_window(at(6, 0, 30)), "Sunday 00:30 belongs to Saturday's window");
    assert!(!night.in_window(at(6, 23, 30)), "Sunday night");
    let bad = AutoUpdate { start: "25:00".into(), end: "01:00".into(), batch: 1, ..AutoUpdate::default() };
    assert!(bad.validate().is_err());
}

fn person(disabled: bool) -> forge_core::model::User {
    forge_core::model::User {
        id: forge_core::UserId::new(),
        username: None,
        email: Some(format!("p{}@example.com", forge_core::UserId::new())),
        display_name: "P".into(),
        password_hash: None,
        totp_secret_sealed: None,
        oidc_subject: None,
        disabled,
        created_at: forge_core::Timestamp(0),
    }
}

fn applied(u: &forge_core::model::User, at: i64) -> AppliedBy {
    AppliedBy {
        principal: forge_core::Principal::User(u.id),
        context: forge_core::AuthzContext { mfa: true },
        at: forge_core::Timestamp(at),
    }
}

#[test]
fn automatic_rollouts_need_an_enabled_person_with_recent_mfa() {
    let now = forge_core::Timestamp(200 * 86_400_000);
    let ok = person(false);
    let fresh = now.0 - 89 * 86_400_000;
    assert_eq!(auto_refusal(Some(&ok), &applied(&ok, fresh), now), None);
    let stale = auto_refusal(Some(&ok), &applied(&ok, now.0 - 91 * 86_400_000), now).unwrap();
    assert!(stale.contains("90 days"), "{stale}");
    let off = person(true);
    assert!(auto_refusal(Some(&off), &applied(&off, fresh), now).unwrap().contains("disabled"));
    assert!(auto_refusal(None, &applied(&ok, fresh), now).unwrap().contains("no longer exists"));
}

#[test]
fn the_unsaved_setting_is_off_and_valid() {
    let a = AutoUpdate::default();
    assert!(!a.enabled);
    assert_eq!((a.start.as_str(), a.end.as_str(), a.batch), ("02:00", "05:00", 1));
    assert!(a.validate().is_ok(), "turning it on without other changes must be accepted");
}
