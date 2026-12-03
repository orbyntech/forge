//! The state of each check: attempts, thresholds and keys.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use forge_catalog::health::{Check, Purpose};

use super::*;

/// One attempt's outcome.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Attempt {
    pub ok: bool,
    pub reason: String,
    pub detail: String,
    pub generation: String,
}

/// The result kept per app and purpose, and what was last reported.
#[derive(Debug, Clone)]
pub(crate) struct Tracked {
    pub(crate) state: &'static str,
    pub(crate) reason: String,
    pub(crate) detail: String,
    pub(crate) generation: String,
    pub(crate) failures: u32,
    pub(crate) successes: u32,
    pub(crate) observed_at_ms: i64,
    /// How long a report of this check counts as current.
    pub(crate) fresh_for: Duration,
    /// The policy revision the check ran under.
    pub(crate) revision: i64,
    pub(crate) reported: Option<(&'static str, String, Instant)>,
    /// `unknown` because the node will not run the check until someone
    /// changes the node or the app: a startup check in this state holds
    /// nothing back.
    pub(crate) permanent: bool,
    /// Periods in a row the node had no place for the check.
    pub(crate) throttled: u32,
}

/// Periods in a row a check may find no free place before that counts as a
/// failed attempt (`timeout`): a check that never runs must not look
/// neutral for ever.
pub(crate) const MAX_THROTTLED: u32 = 3;

/// Thresholds of one check.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Thresholds {
    pub(crate) failures: u32,
    pub(crate) successes: u32,
}

/// The default check's thresholds.
pub(crate) const DEFAULT_THRESHOLDS: Thresholds = Thresholds { failures: FAILURE_THRESHOLD, successes: 1 };

impl Tracked {
    pub(crate) const fn new() -> Self {
        Self {
            state: "pending",
            reason: String::new(),
            detail: String::new(),
            generation: String::new(),
            failures: 0,
            successes: 0,
            observed_at_ms: 0,
            fresh_for: FRESH_FOR,
            revision: 0,
            reported: None,
            permanent: false,
            throttled: 0,
        }
    }

    /// Applies one attempt with the thresholds; a new generation starts
    /// counting afresh.
    pub(crate) fn apply(&mut self, a: Attempt, now_ms: i64, t: Thresholds) {
        if a.generation != self.generation {
            self.failures = 0;
            self.successes = 0;
            self.generation = a.generation;
        }

        if a.ok {
            self.failures = 0;
            self.successes = self.successes.saturating_add(1);

            if self.successes >= t.successes {
                self.state = "passing";
            }
        } else {
            self.successes = 0;
            self.failures = self.failures.saturating_add(1);

            if self.failures >= t.failures {
                self.state = "failing";
            }
        }

        // A pass can carry a note (`ambiguous_port`: only the unit was
        // checked); keep it so it reaches the server.
        self.reason = a.reason;
        self.detail = a.detail;
        self.observed_at_ms = now_ms;
    }

    /// Applies one attempt of a startup check: `waiting` until the first
    /// success (`succeeded`) or `failures` failed attempts (`exhausted`).
    /// Both are final for the generation; a new generation starts again.
    pub(crate) fn apply_startup(&mut self, a: Attempt, now_ms: i64, t: Thresholds) {
        if a.generation != self.generation || !matches!(self.state, "waiting" | "succeeded" | "exhausted") {
            self.failures = 0;
            self.state = "waiting";
            self.generation = a.generation;
        }

        if matches!(self.state, "succeeded" | "exhausted") {
            return;
        }

        if a.ok {
            self.state = "succeeded";
        } else {
            self.failures = self.failures.saturating_add(1);

            if self.failures >= t.failures {
                self.state = "exhausted";
            }
        }

        self.reason = a.reason;
        self.detail = a.detail;
        self.observed_at_ms = now_ms;
    }

    /// A state that needs no attempt (`disabled`, `pending`, `unknown`).
    pub(crate) fn set(&mut self, state: &'static str, reason: &str, detail: &str, now_ms: i64) {
        self.state = state;
        reason.clone_into(&mut self.reason);
        detail.clone_into(&mut self.detail);
        self.failures = 0;
        self.successes = 0;
        self.observed_at_ms = now_ms;
    }
}

/// (environment, app, purpose, check name).
pub(crate) type Key = (String, String, String, String);
/// Results per check.
pub(crate) type TrackedMap = HashMap<Key, Tracked>;

/// Three periods, and never less than [`FRESH_FOR`].
pub(crate) fn fresh_for(c: &Check) -> Duration {
    Duration::from_secs(u64::from(c.period_secs) * 3).max(FRESH_FOR)
}

pub(crate) fn key_of(d: &Descriptor, purpose: Purpose, check: &str) -> Key {
    (d.environment.clone(), d.name.clone(), purpose.as_str().to_owned(), check.to_owned())
}
