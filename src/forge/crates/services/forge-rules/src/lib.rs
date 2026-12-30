//! Rule evaluation shared by alerts (#11), automation event rules (#8) and
//! node alarms (#14). Pure: no I/O, no clock of its own, no Forge types.
//!
//! A [`RuleSpec`] says when a condition holds (the trigger and its [`Mode`])
//! and when it is over (the [`Recovery`]). A [`Tracker`] holds one series'
//! state: feed it [`Sample`]s in time order with [`Tracker::observe`] and
//! call [`Tracker::tick`] on a timer; each returns the [`Event`]s that
//! happened. The tracker is serializable, so an evaluator that restarts
//! keeps its timers instead of silently resetting them.
//!
//! Semantics (issue #11, section 2):
//!
//! * Every sample is evidence only until its `valid_until`. Time not covered
//!   by valid evidence is **unknown**: it is neither a breach nor a
//!   recovery. Unknown interrupts a pending condition and a pending
//!   recovery; a firing condition stays firing until valid recovery
//!   evidence returns.
//! * Samples must arrive in time order. A sample at or before the last one
//!   is a duplicate or late and is ignored; one too far in the future is
//!   refused. Both are reported, never applied.
//! * Recovery is separate from the trigger (hysteresis): "CPU > 85 % for 30
//!   minutes" fires, "CPU < 75 % for 5 minutes" clears.

use serde::{Deserialize, Serialize};

mod tracker;

pub use tracker::Tracker;

/// A sample this far ahead of the evaluator's clock is refused.
pub const MAX_FUTURE_MS: i64 = 30_000;
/// Longest duration or window a rule may use.
pub const MAX_SPAN_MS: i64 = 24 * 3600 * 1000;
/// Samples a tracker keeps for window modes.
pub const MAX_WINDOW_SAMPLES: usize = 10_000;

/// An observed value.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum Value {
    /// A measurement (`85.5`), in the unit the rule names.
    Num(f64),
    /// A state (`failing`, `stopped`).
    State(String),
}

/// How a number is compared with the threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Cmp {
    Gt,
    Ge,
    Lt,
    Le,
    Eq,
    Ne,
}

impl Cmp {
    fn holds(self, v: f64, t: f64) -> bool {
        match self {
            Cmp::Gt => v > t,
            Cmp::Ge => v >= t,
            Cmp::Lt => v < t,
            Cmp::Le => v <= t,
            Cmp::Eq => (v - t).abs() < f64::EPSILON,
            Cmp::Ne => (v - t).abs() >= f64::EPSILON,
        }
    }

    /// `>`, `<`, … for descriptions.
    #[must_use]
    pub const fn symbol(self) -> &'static str {
        match self {
            Cmp::Gt => ">",
            Cmp::Ge => "≥",
            Cmp::Lt => "<",
            Cmp::Le => "≤",
            Cmp::Eq => "=",
            Cmp::Ne => "≠",
        }
    }
}

/// What one value must be for the condition to hold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Condition {
    /// A measurement compared with a threshold.
    Threshold { cmp: Cmp, value: f64 },
    /// The state is one of these.
    StateIn { states: Vec<String> },
    /// The state is none of these (and known).
    StateNotIn { states: Vec<String> },
}

impl Condition {
    /// Whether `v` satisfies the condition; a value of the wrong kind never
    /// does.
    #[must_use]
    pub fn holds(&self, v: &Value) -> bool {
        match (self, v) {
            (Condition::Threshold { cmp, value }, Value::Num(n)) => cmp.holds(*n, *value),
            (Condition::StateIn { states }, Value::State(s)) => states.iter().any(|x| x == s),
            (Condition::StateNotIn { states }, Value::State(s)) => !states.iter().any(|x| x == s),
            _ => false,
        }
    }

    fn validate(&self) -> Result<(), String> {
        match self {
            Condition::Threshold { value, .. } if !value.is_finite() => {
                Err("the threshold must be a finite number".into())
            }
            Condition::StateIn { states } | Condition::StateNotIn { states }
                if states.is_empty() || states.len() > 32 || states.iter().any(|s| s.is_empty() || s.len() > 64) =>
            {
                Err("list 1 to 32 states of 1 to 64 characters".into())
            }
            _ => Ok(()),
        }
    }

    /// `> 85`, `in failing, stopped`.
    #[must_use]
    pub fn describe(&self) -> String {
        match self {
            Condition::Threshold { cmp, value } => format!("{} {value}", cmp.symbol()),
            Condition::StateIn { states } => format!("is {}", states.join(" or ")),
            Condition::StateNotIn { states } => format!("is not {}", states.join(" or ")),
        }
    }
}

/// When the trigger counts as met (issue #11 rule semantics).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum Mode {
    /// The latest valid sample meets the condition (state changes, events).
    Immediate,
    /// Every valid sample for `for_ms`, without a gap in the evidence.
    Sustained { for_ms: i64 },
    /// The time-weighted average over the last `window_ms` meets the
    /// condition, with at least `min_coverage_pct` of the window covered by
    /// valid evidence. Numbers only.
    WindowAverage { window_ms: i64, min_coverage_pct: u8 },
    /// At least `count` distinct breaches started in the last `window_ms`.
    /// A breach starts when the condition becomes true after being false; a
    /// start less than `min_spacing_ms` after the previous one does not
    /// count, so faster sampling cannot inflate the count.
    Repeated { count: u32, window_ms: i64, min_spacing_ms: i64 },
    /// Any valid sample in the last `window_ms` met the condition (a single
    /// spike). It clears once no such sample is left in the window.
    AnyInWindow { window_ms: i64 },
}

/// When a firing condition is over.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Recovery {
    /// What every valid sample must meet to recover. `None`: the trigger is
    /// no longer met (for window modes: the window no longer qualifies, with
    /// enough coverage).
    #[serde(default)]
    pub condition: Option<Condition>,
    /// How long recovery must hold before the alarm resolves.
    #[serde(default)]
    pub hold_ms: i64,
}

/// A rule's evaluable part.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RuleSpec {
    pub trigger: Condition,
    pub mode: Mode,
    pub recovery: Recovery,
}

impl RuleSpec {
    /// Checks bounds: finite thresholds, spans within a day, sane counts.
    pub fn validate(&self) -> Result<(), String> {
        self.trigger.validate()?;

        if let Some(c) = &self.recovery.condition {
            c.validate()?;
        }

        let span = |name: &str, v: i64, min: i64| {
            if (min..=MAX_SPAN_MS).contains(&v) {
                Ok(())
            } else {
                Err(format!("{name} must be between {min} ms and 24 hours"))
            }
        };
        span("the recovery hold", self.recovery.hold_ms, 0)?;

        match &self.mode {
            Mode::Immediate => {}
            Mode::Sustained { for_ms } => span("the duration", *for_ms, 1_000)?,
            Mode::WindowAverage { window_ms, min_coverage_pct } => {
                span("the window", *window_ms, 1_000)?;

                if !(1..=100).contains(min_coverage_pct) {
                    return Err("the minimum coverage is 1 to 100 %".into());
                }

                if !matches!(self.trigger, Condition::Threshold { .. }) {
                    return Err("an average needs a numeric threshold".into());
                }
            }
            Mode::Repeated { count, window_ms, min_spacing_ms } => {
                span("the window", *window_ms, 1_000)?;
                span("the spacing", *min_spacing_ms, 0)?;

                if !(1..=1000).contains(count) {
                    return Err("the count is 1 to 1000".into());
                }
            }
            Mode::AnyInWindow { window_ms } => span("the window", *window_ms, 1_000)?,
        }

        Ok(())
    }

    /// `> 85 for 30 min`, for messages and the UI.
    #[must_use]
    pub fn describe(&self) -> String {
        let c = self.trigger.describe();
        let mins = |ms: i64| {
            if ms % 60_000 == 0 { format!("{} min", ms / 60_000) } else { format!("{} s", ms / 1000) }
        };

        match &self.mode {
            Mode::Immediate => c,
            Mode::Sustained { for_ms } => format!("{c} for {}", mins(*for_ms)),
            Mode::WindowAverage { window_ms, .. } => format!("average {c} over {}", mins(*window_ms)),
            Mode::Repeated { count, window_ms, .. } => format!("{c} at least {count} times in {}", mins(*window_ms)),
            Mode::AnyInWindow { window_ms } => format!("{c} at any time in {}", mins(*window_ms)),
        }
    }
}

/// One timestamped piece of evidence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sample {
    /// When it was observed (evaluator clock, ms).
    pub at: i64,
    /// Until when it counts as evidence; after that the series is unknown.
    pub valid_until: i64,
    /// `None`: explicitly unknown (stale, executor unreachable).
    pub value: Option<Value>,
}

/// Where a series stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "phase", rename_all = "snake_case")]
pub enum Phase {
    Normal,
    /// The trigger holds but not yet long enough (sustained mode).
    Pending {
        since: i64,
    },
    Firing {
        since: i64,
    },
}

/// What happened while evaluating.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Became pending (sustained mode).
    Pending { at: i64 },
    /// Pending ended without firing (the condition stopped holding or the
    /// evidence became unknown).
    PendingCancelled { at: i64, unknown: bool },
    /// Fired; `value` is the evidence that completed it (the average for
    /// a window).
    Fired { at: i64, value: Option<Value> },
    /// Recovery held long enough.
    Resolved { at: i64, value: Option<Value> },
}

/// Why a sample was not applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refused {
    /// At or before the last applied sample: a duplicate or late arrival.
    Late,
    /// More than [`MAX_FUTURE_MS`] ahead of the evaluator's clock.
    Future,
    /// `valid_until` before `at`.
    Invalid,
}

#[cfg(test)]
mod tests;
