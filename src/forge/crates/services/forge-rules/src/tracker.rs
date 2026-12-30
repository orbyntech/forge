//! The evaluation of one series: applies its samples in time order and says
//! when the condition fires and when it is over.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use crate::{Event, MAX_FUTURE_MS, MAX_WINDOW_SAMPLES, Mode, Phase, Refused, RuleSpec, Sample, Value};

/// One series' evaluation state. Serializable: persist it between runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tracker {
    pub phase: Phase,
    /// The last applied sample time (checkpoint; later samples only).
    last_at: Option<i64>,
    /// The latest sample.
    latest: Option<Sample>,
    /// Start of the current unbroken run of valid samples meeting the
    /// trigger.
    breach_since: Option<i64>,
    /// Start of the current unbroken run of valid recovery evidence.
    clear_since: Option<i64>,
    /// Samples kept for window modes (bounded).
    window: VecDeque<Sample>,
    /// Starts of distinct breaches (repeated mode).
    breach_starts: VecDeque<i64>,
}

impl Default for Tracker {
    fn default() -> Self {
        Self {
            phase: Phase::Normal,
            last_at: None,
            latest: None,
            breach_since: None,
            clear_since: None,
            window: VecDeque::new(),
            breach_starts: VecDeque::new(),
        }
    }
}

impl Tracker {
    /// Creates an empty tracker.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Whether there is valid evidence at `now`.
    #[must_use]
    pub fn known(&self, now: i64) -> bool {
        self.latest.as_ref().is_some_and(|s| s.value.is_some() && now < s.valid_until)
    }

    /// The latest value, if still valid at `now`.
    #[must_use]
    pub fn current(&self, now: i64) -> Option<&Value> {
        self.latest.as_ref().filter(|s| now < s.valid_until).and_then(|s| s.value.as_ref())
    }

    /// Applies one sample (in time order) and evaluates at `now`.
    pub fn observe(&mut self, spec: &RuleSpec, s: Sample, now: i64) -> Result<Vec<Event>, Refused> {
        if s.valid_until < s.at {
            return Err(Refused::Invalid);
        }

        if s.at > now + MAX_FUTURE_MS {
            return Err(Refused::Future);
        }

        if self.last_at.is_some_and(|l| s.at <= l) {
            return Err(Refused::Late);
        }

        // A gap between the previous sample's validity and this one breaks
        // every run: nothing is known about that time.
        let gap = self.latest.as_ref().is_some_and(|p| s.at > p.valid_until);
        if gap {
            self.breach_since = None;
            self.clear_since = None;
        }

        let meets = s.value.as_ref().is_some_and(|v| spec.trigger.holds(v));
        let recovers = s.value.as_ref().is_some_and(|v| self.recovery_holds(spec, v));

        match &s.value {
            None => {
                self.breach_since = None;
                self.clear_since = None;
            }
            Some(_) => {
                if meets {
                    if self.breach_since.is_none() {
                        self.note_breach_start(spec, s.at);
                    }

                    self.breach_since.get_or_insert(s.at);
                } else {
                    self.breach_since = None;
                }

                if recovers {
                    self.clear_since.get_or_insert(s.at);
                } else {
                    self.clear_since = None;
                }
            }
        }

        self.last_at = Some(s.at);

        if matches!(spec.mode, Mode::WindowAverage { .. } | Mode::AnyInWindow { .. }) {
            self.window.push_back(s.clone());

            while self.window.len() > MAX_WINDOW_SAMPLES {
                self.window.pop_front();
            }
        }

        self.latest = Some(s);

        Ok(self.tick(spec, now))
    }

    fn note_breach_start(&mut self, spec: &RuleSpec, at: i64) {
        if let Mode::Repeated { min_spacing_ms, .. } = spec.mode {
            if self.breach_starts.back().is_none_or(|last| at - last >= min_spacing_ms) {
                self.breach_starts.push_back(at);
            }
            while self.breach_starts.len() > MAX_WINDOW_SAMPLES {
                self.breach_starts.pop_front();
            }
        }
    }

    /// Recovery evidence from one value: the recovery condition, or the
    /// trigger not met.
    fn recovery_holds(&self, spec: &RuleSpec, v: &Value) -> bool {
        match &spec.recovery.condition {
            Some(c) => c.holds(v),
            None => !spec.trigger.holds(v),
        }
    }

    /// Evaluates at `now` without a new sample (call on a timer): ends runs
    /// whose evidence ran out and fires or resolves when due.
    pub fn tick(&mut self, spec: &RuleSpec, now: i64) -> Vec<Event> {
        let mut out = Vec::new();
        let known = self.known(now);
        if !known {
            // Unknown: no run continues past the evidence.
            self.breach_since = None;
            self.clear_since = None;
        }

        self.trim_window(spec, now);

        match self.phase {
            Phase::Normal | Phase::Pending { .. } => {
                let (met, value) = self.trigger_met(spec, now);
                if met {
                    self.phase = Phase::Firing { since: now };
                    self.clear_since = None;
                    out.push(Event::Fired { at: now, value });
                } else if let (Mode::Sustained { .. }, Some(since)) = (&spec.mode, self.breach_since) {
                    if self.phase == Phase::Normal {
                        self.phase = Phase::Pending { since };
                        out.push(Event::Pending { at: since });
                    }
                } else if let Phase::Pending { .. } = self.phase {
                    self.phase = Phase::Normal;
                    out.push(Event::PendingCancelled { at: now, unknown: !known });
                }
            }
            Phase::Firing { .. } => {
                if self.recovered(spec, now) {
                    self.phase = Phase::Normal;
                    self.breach_since = None;
                    self.breach_starts.clear();
                    out.push(Event::Resolved { at: now, value: self.current(now).cloned() });
                }
            }
        }

        out
    }

    fn trim_window(&mut self, spec: &RuleSpec, now: i64) {
        let w = match spec.mode {
            Mode::WindowAverage { window_ms, .. } | Mode::AnyInWindow { window_ms } => window_ms,
            Mode::Repeated { window_ms, .. } => {
                while self.breach_starts.front().is_some_and(|t| *t < now - window_ms) {
                    self.breach_starts.pop_front();
                }

                return;
            }
            _ => return,
        };

        // Keep one sample that started before the window: it may cover its
        // beginning.
        while self.window.len() > 1 && self.window.get(1).is_some_and(|s| s.at <= now - w) {
            self.window.pop_front();
        }
    }

    /// Whether the trigger is met at `now`, and the evidence value.
    fn trigger_met(&self, spec: &RuleSpec, now: i64) -> (bool, Option<Value>) {
        match &spec.mode {
            Mode::Immediate => {
                let v = self.current(now).cloned();
                (v.as_ref().is_some_and(|v| spec.trigger.holds(v)), v)
            }
            Mode::Sustained { for_ms } => {
                let met = self.known(now) && self.breach_since.is_some_and(|t| now - t >= *for_ms);
                (met, self.current(now).cloned())
            }
            Mode::WindowAverage { window_ms, min_coverage_pct } => match self.average(now, *window_ms) {
                Some((avg, coverage)) if coverage * 100.0 >= f64::from(*min_coverage_pct) => {
                    (spec.trigger.holds(&Value::Num(avg)), Some(Value::Num(avg)))
                }
                _ => (false, None),
            },
            Mode::Repeated { count, .. } => {
                let n = self.breach_starts.len();
                (u32::try_from(n).unwrap_or(u32::MAX) >= *count, self.current(now).cloned())
            }
            Mode::AnyInWindow { window_ms } => {
                let hit = self
                    .window
                    .iter()
                    .rev()
                    .filter(|s| s.at > now - window_ms)
                    .find(|s| s.value.as_ref().is_some_and(|v| spec.trigger.holds(v)));
                (hit.is_some(), hit.and_then(|s| s.value.clone()))
            }
        }
    }

    /// Since when a firing condition is over while the recovery hold still
    /// runs; `None` when it is not firing or not over. It resolves
    /// `recovery.hold_ms` after that, unless it comes back.
    #[must_use]
    pub fn recovering_since(&self, spec: &RuleSpec, now: i64) -> Option<i64> {
        self.clear_since.filter(|_| matches!(self.phase, Phase::Firing { .. }) && self.is_over(spec, now))
    }

    /// Whether a firing condition has recovered at `now`. Never on unknown
    /// evidence.
    fn recovered(&self, spec: &RuleSpec, now: i64) -> bool {
        self.is_over(spec, now) && self.clear_since.is_some_and(|t| now - t >= spec.recovery.hold_ms)
    }

    /// Whether the evidence at `now` says that a firing condition is over,
    /// however short that is so.
    fn is_over(&self, spec: &RuleSpec, now: i64) -> bool {
        if !self.known(now) || self.clear_since.is_none() {
            return false;
        }

        match (&spec.mode, &spec.recovery.condition) {
            // Window modes without their own recovery: the window no longer
            // qualifies.
            (Mode::WindowAverage { window_ms, min_coverage_pct }, None) => match self.average(now, *window_ms) {
                Some((avg, cov)) if cov * 100.0 >= f64::from(*min_coverage_pct) => {
                    !spec.trigger.holds(&Value::Num(avg))
                }
                _ => false,
            },
            (Mode::AnyInWindow { .. } | Mode::Repeated { .. }, None) => !self.trigger_met(spec, now).0,
            _ => true,
        }
    }

    /// Time-weighted average of numeric evidence over `[now - window, now]`
    /// and the share of the window it covers. Each sample counts from its
    /// time until the next sample or the end of its validity.
    fn average(&self, now: i64, window: i64) -> Option<(f64, f64)> {
        let start = now - window;
        let mut weighted = 0.0;
        let mut covered = 0_i64;
        let samples: Vec<&Sample> = self.window.iter().collect();
        for (i, s) in samples.iter().enumerate() {
            let Some(Value::Num(v)) = s.value else { continue };
            let next = samples.get(i + 1).map_or(now, |n| n.at);
            let from = s.at.max(start);
            let to = next.min(s.valid_until).min(now);
            if to > from {
                #[allow(
                    clippy::cast_precision_loss,
                    reason = "millisecond spans; f64 is exact far beyond any rule window"
                )]
                {
                    weighted += v * (to - from) as f64;
                }
                covered += to - from;
            }
        }
        if covered == 0 {
            return None;
        }
        #[allow(clippy::cast_precision_loss, reason = "millisecond spans; f64 is exact far beyond any rule window")]
        Some((weighted / covered as f64, covered as f64 / window as f64))
    }
}
