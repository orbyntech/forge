//! Reports a tripped limiter once per caller and window, so refusals are
//! audited without letting a caller flood the audit log.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::Duration;

use forge_core::Timestamp;

/// Keys remembered at most; when full of keys still inside their window,
/// the oldest report is forgotten to make room, so a new key is reported.
const MAX_KEYS: usize = 20_000;

/// When each key was last reported, by the `Clock` port's time.
#[derive(Debug)]
pub struct OncePerWindow {
    reported: Mutex<HashMap<String, Timestamp>>,
    window_ms: i64,
}

impl OncePerWindow {
    /// Reports each key at most once per `window`.
    #[must_use]
    pub fn new(window: Duration) -> Self {
        Self { reported: Mutex::default(), window_ms: i64::try_from(window.as_millis()).unwrap_or(i64::MAX) }
    }

    /// Whether a refusal for `key` at `now` should be reported: the first in
    /// its window. A poisoned lock reports, so a refusal is never lost.
    pub fn first(&self, key: &str, now: Timestamp) -> bool {
        let Ok(mut map) = self.reported.lock() else { return true };

        // A report from the future (the clock stepped back) is stale.
        let fresh = |at: &Timestamp| (0..self.window_ms).contains(&now.0.saturating_sub(at.0));

        if map.get(key).is_some_and(fresh) {
            return false;
        }

        if map.len() >= MAX_KEYS && !map.contains_key(key) {
            map.retain(|_, at| fresh(at));

            if map.len() >= MAX_KEYS {
                let oldest = map.iter().min_by_key(|(_, at)| at.0).map(|(k, _)| k.clone());

                if let Some(oldest) = oldest {
                    map.remove(&oldest);
                }
            }
        }

        map.insert(key.to_owned(), now);

        true
    }

    /// Forgets `key`'s report: its limiter let a request through, so the
    /// next time it trips starts a new lockout that is reported again.
    pub fn forget(&self, key: &str) {
        if let Ok(mut map) = self.reported.lock() {
            map.remove(key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_key_is_reported_once_per_window() {
        let once = OncePerWindow::new(Duration::from_secs(60));
        assert!(once.first("a", Timestamp(0)));
        assert!(!once.first("a", Timestamp(59_999)));
        assert!(once.first("b", Timestamp(1)), "keys are separate");
        assert!(once.first("a", Timestamp(60_000)), "a new window reports again");
        assert!(!once.first("a", Timestamp(60_001)));
    }

    #[test]
    fn a_forgotten_key_and_a_clock_step_back_report_again() {
        let once = OncePerWindow::new(Duration::from_secs(60));
        assert!(once.first("a", Timestamp(10_000)));
        once.forget("a");
        assert!(once.first("a", Timestamp(10_001)), "a new lockout is reported");
        assert!(once.first("a", Timestamp(5_000)), "a report from the future is stale");
    }

    #[test]
    fn a_full_table_still_reports_a_new_key() {
        let once = OncePerWindow::new(Duration::from_secs(60));

        for i in 0..MAX_KEYS {
            assert!(once.first(&format!("k{i}"), Timestamp(i64::try_from(i).unwrap())));
        }

        assert!(once.first("new", Timestamp(30_000)));
        assert!(!once.first("new", Timestamp(30_001)));
        assert!(once.reported.lock().unwrap().len() <= MAX_KEYS);
    }
}
