//! How long an idle heartbeat is held (D-214).
//!
//! Each hold is drawn at random between four fifths of
//! `heartbeat_hold_secs` and all of it (20 to 25 s by default). With a fixed
//! hold, a push that wakes every held poll at once (the names sync, a
//! restart) leaves the whole fleet polling in step from then on, and the
//! server sees every heartbeat in the same second. A random hold lets the
//! polls drift apart again within a few rounds. The longest hold is still
//! `heartbeat_hold_secs`, so nothing that waits for it changes.

use std::time::Duration;

/// A random hold for one idle heartbeat, at most `max`.
#[must_use]
pub fn idle_hold(max: Duration) -> Duration {
    hold_from(max, u64::from_le_bytes(forge_secrets::crypto::random_bytes::<8>()))
}

/// The hold for the random draw `r`: `max` less up to a fifth of it, to the
/// nanosecond, so two draws almost never match.
fn hold_from(max: Duration, r: u64) -> Duration {
    let span = u64::try_from((max / 5).as_nanos()).unwrap_or(u64::MAX);

    max.saturating_sub(Duration::from_nanos(r % span.saturating_add(1)))
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    const MAX: Duration = Duration::from_secs(25);

    #[test]
    fn the_hold_stays_between_four_fifths_of_the_maximum_and_all_of_it() {
        assert_eq!(hold_from(MAX, 0), MAX);
        assert_eq!(hold_from(MAX, 5_000_000_000), Duration::from_secs(20));
        assert_eq!(hold_from(MAX, 5_000_000_001), MAX);

        for r in [1, 7, 4_999_999_999, u64::MAX / 3, u64::MAX] {
            let h = hold_from(MAX, r);
            assert!(h >= Duration::from_secs(20) && h <= MAX, "{r}: {h:?}");
        }

        for _ in 0..1_000 {
            let h = idle_hold(MAX);
            assert!(h >= Duration::from_secs(20) && h <= MAX, "{h:?}");
        }

        assert_eq!(idle_hold(Duration::ZERO), Duration::ZERO);
    }

    /// Every poll draws its own hold: different draws always give different
    /// holds (to the nanosecond), and real draws vary.
    #[test]
    fn two_polls_do_not_get_the_same_hold() {
        let by_draw: HashSet<Duration> = (0..1_000).map(|r| hold_from(MAX, r * 4_999_999)).collect();

        assert_eq!(by_draw.len(), 1_000);

        let drawn: HashSet<Duration> = (0..100).map(|_| idle_hold(MAX)).collect();

        assert!(drawn.len() > 90, "real draws vary: {}", drawn.len());
    }
}
