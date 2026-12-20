//! Windows of equal time buckets for statistics answers (deployments per
//! hour or day, alarms per day): aligned to the bucket width in UTC, the
//! last bucket holding now, at most [`MAX_BUCKETS`] of them.

use serde::{Deserialize, Serialize};

use crate::clock::Timestamp;

/// Most buckets one statistics answer holds.
pub const MAX_BUCKETS: i64 = 200;

/// The width of a statistics bucket.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BucketWidth {
    Hour,
    #[default]
    Day,
}

impl BucketWidth {
    /// The width in milliseconds.
    #[must_use]
    pub const fn step_ms(self) -> i64 {
        match self {
            Self::Hour => 3_600_000,
            Self::Day => 86_400_000,
        }
    }

    /// How far back a request without `since` looks: 48 hours, or 30 days.
    #[must_use]
    pub const fn default_span_ms(self) -> i64 {
        match self {
            Self::Hour => 48 * 3_600_000,
            Self::Day => 30 * 86_400_000,
        }
    }
}

/// `count` buckets of `step_ms` from `from`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TimeWindow {
    pub from: Timestamp,
    pub step_ms: i64,
    pub count: i64,
}

impl TimeWindow {
    /// The window from `since` (default: the width's span back from `now`)
    /// to `now`, cut to the newest [`MAX_BUCKETS`] buckets. A `since` after
    /// `now` is `now`.
    #[must_use]
    pub fn new(since: Option<Timestamp>, now: Timestamp, width: BucketWidth) -> Self {
        let step = width.step_ms();
        let last = now.0.div_euclid(step) * step;
        let since = since.map_or(now.0 - width.default_span_ms(), |s| s.0).min(now.0);
        let from = (since.div_euclid(step) * step).max(last - (MAX_BUCKETS - 1) * step);

        Self { from: Timestamp(from), step_ms: step, count: (last - from) / step + 1 }
    }

    /// The start of each bucket, epoch ms, oldest first.
    pub fn starts(&self) -> impl Iterator<Item = i64> {
        let (from, step) = (self.from.0, self.step_ms);

        (0..self.count).map(move |i| from + i * step)
    }
}

#[cfg(test)]
mod tests;
