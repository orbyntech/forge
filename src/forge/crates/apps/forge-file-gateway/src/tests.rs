//! Tests for the session slots.

use crate::limits::Sessions;

#[test]
fn session_slots_are_reserved_at_login_and_counted_per_channel() {
    let s = Sessions::default();

    // Limit 2: two logins fit, a third is refused before any channel opens.
    assert!(s.reserve(1, "g", 2));
    assert!(s.reserve(2, "g", 2));
    assert!(!s.reserve(3, "g", 2));

    // Another grant has its own limit.
    assert!(s.reserve(4, "other", 1));

    // The first channel uses the login's slot; a second one on the same
    // connection needs a free slot.
    assert!(s.open_channel(1, 2));
    assert!(!s.open_channel(1, 2));
    s.remove(2);
    assert!(s.open_channel(1, 2));
    assert!(!s.reserve(5, "g", 2));

    // Closing a channel frees its slot.
    s.close_channel(1);
    assert!(s.reserve(5, "g", 2));

    // Unknown connections never get a channel.
    assert!(!s.open_channel(99, 10));
}

#[test]
fn take_grant_removes_only_that_grants_connections() {
    let s = Sessions::default();
    assert!(s.reserve(1, "g", 5));
    assert!(s.reserve(2, "g", 5));
    assert!(s.reserve(3, "other", 5));

    // No handles yet (login not finished): removed, nothing to close.
    assert!(s.take_grant("g").is_empty());
    assert!(s.reserve(4, "g", 2) && s.reserve(5, "g", 2));
    assert!(!s.reserve(6, "other", 1));
}
