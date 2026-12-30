//! Log searches (D-128), moved from forge-server (D-141). They run under
//! the runtime limits of D-136: a cap on searches at once (more answer
//! busy), a maximum lookback, and per-query timeout, threads and memory
//! passed to the engine. The query's scope (which services and nodes) is
//! decided by forge-server from the caller's permissions.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use forge_analytics_proto::WorkerError;
use forge_analytics_proto::tuning::Tuning;
use forge_core::Timestamp;
use forge_core::analytics::{Histogram, HistogramBucket};
use forge_core::log_filter::{MAX_VALUES, ValueCounts, ValueSource};
use forge_core::logs::{LogBucket, LogEvent, LogQuery};
use tokio::sync::watch;

use crate::analytics::Analytics;

const DAY_MS: i64 = 24 * 3_600_000;
const WEEK_MS: i64 = 7 * DAY_MS;
const HISTOGRAM_BUCKETS: i64 = 60;

/// Histogram steps people read easily, in ms.
const STEPS: [i64; 14] = [
    1_000,
    5_000,
    10_000,
    30_000,
    60_000,
    300_000,
    600_000,
    1_800_000,
    3_600_000,
    10_800_000,
    21_600_000,
    43_200_000,
    86_400_000,
    604_800_000,
];

/// The smallest readable step that splits `window` into at most 60 buckets;
/// whole weeks for a window of more than 60 of them.
#[must_use]
pub fn histogram_step(window: i64) -> i64 {
    let want = (window / HISTOGRAM_BUCKETS).max(1);
    STEPS
        .iter()
        .copied()
        .find(|s| *s >= want)
        .unwrap_or_else(|| (want / WEEK_MS).saturating_add(1).saturating_mul(WEEK_MS))
}

/// Folds level counts into one bucket per step, empty steps included.
#[must_use]
pub fn fold_histogram(from: i64, to: i64, step: i64, rows: &[LogBucket]) -> Vec<HistogramBucket> {
    let start = from - from.rem_euclid(step);
    let mut buckets: Vec<HistogramBucket> = (0..)
        .map(|i| start + i * step)
        .take_while(|t| *t < to)
        .map(|t| HistogramBucket { t, counts: HashMap::new() })
        .collect();

    for r in rows {
        if let Ok(i) = usize::try_from((r.t - start).div_euclid(step))
            && let Some(b) = buckets.get_mut(i)
        {
            *b.counts.entry(r.level).or_default() += r.count;
        }
    }

    buckets
}

/// Counts a running search; released on drop.
struct SearchSlot<'a>(&'a AtomicUsize);

impl Drop for SearchSlot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// The log search service.
#[derive(Debug)]
pub struct Search {
    analytics: Arc<Analytics>,
    tuning: watch::Receiver<Tuning>,
    running: AtomicUsize,
}

impl Search {
    #[must_use]
    pub fn new(analytics: Arc<Analytics>, tuning: watch::Receiver<Tuning>) -> Self {
        Self { analytics, tuning, running: AtomicUsize::new(0) }
    }

    /// Takes a search slot, or `SearchBusy` when all are in use.
    fn slot(&self) -> Result<SearchSlot<'_>, WorkerError> {
        let max = self.tuning.borrow().search_max_concurrent as usize;
        let running = self.running.fetch_add(1, Ordering::AcqRel);
        let slot = SearchSlot(&self.running);

        if running >= max.max(1) {
            return Err(WorkerError::SearchBusy);
        }

        Ok(slot)
    }

    /// `q` with the engine limits and the lookback applied: a window that
    /// starts earlier than the lookback allows is cut to it.
    fn limited(&self, mut q: LogQuery, now: Timestamp) -> LogQuery {
        let t = *self.tuning.borrow();
        q.limits = t.search_limits();

        if t.search_max_lookback_days > 0 {
            let earliest = now.0 - i64::from(t.search_max_lookback_days) * DAY_MS;
            q.from = Some(Timestamp(q.from.map_or(earliest, |f| f.0.max(earliest))));
        }

        q
    }

    /// One page of events.
    pub async fn query(&self, q: LogQuery, now: Timestamp) -> Result<Vec<LogEvent>, WorkerError> {
        let store = self.analytics.usable()?;

        if q.is_empty() {
            return Ok(Vec::new());
        }

        let _slot = self.slot()?;
        let q = self.limited(q, now);

        store.query_logs(&q).await.map_err(|e| WorkerError::Unavailable { reason: e.to_string() })
    }

    /// The most frequent values of `sources`.
    pub async fn values(
        &self,
        q: LogQuery,
        now: Timestamp,
        sources: &[ValueSource],
        limit: u32,
    ) -> Result<ValueCounts, WorkerError> {
        let store = self.analytics.usable()?;

        if q.is_empty() {
            return Ok(ValueCounts::default());
        }

        let _slot = self.slot()?;
        let q = self.limited(q, now);

        store
            .log_values(&q, sources, limit.clamp(1, MAX_VALUES))
            .await
            .map_err(|e| WorkerError::Unavailable { reason: e.to_string() })
    }

    /// Deletes the stored log events `p` selects (issue #93); returns how many.
    pub async fn purge(&self, p: forge_core::analytics::LogPurge) -> Result<u64, WorkerError> {
        let store = self.analytics.usable()?;

        store.purge_logs(p).await.map_err(|e| WorkerError::Unavailable { reason: e.to_string() })
    }

    /// Counts per level of the events that [`Search::query`] pages through.
    /// Without `q.from` the chart starts on the day of the first of them.
    pub async fn histogram(&self, q: LogQuery, now: Timestamp) -> Result<Histogram, WorkerError> {
        let store = self.analytics.usable()?;
        let to = q.to.map_or(now.0, |t| t.0);
        let (has_start, has_end) = (q.from.is_some(), q.to.is_some());

        if q.from.is_some_and(|f| f.0 >= to) {
            return Err(WorkerError::Invalid { reason: "`from` must be before `to`".into() });
        }

        let _slot = self.slot()?;
        let mut q = self.limited(q, now);

        let count = async |q: &LogQuery, step: i64| {
            if q.is_empty() {
                return Ok(Vec::new());
            }

            store.log_histogram(q, step).await.map_err(|e| WorkerError::Unavailable { reason: e.to_string() })
        };

        // After the lookback was applied, so it can differ from what was asked.
        let earliest = q.from.map_or(0, |f| f.0);

        // Days are enough to find the first event, and often for the chart too.
        let (start, days) = if has_start {
            (earliest, None)
        } else {
            let days = count(&q, DAY_MS).await?;
            let first = days.iter().map(|b| b.t).min().unwrap_or(to - DAY_MS);

            (first.max(earliest), Some(days))
        };

        let from = start.clamp(0, (to - 1).max(0));
        let step = histogram_step(to - from);

        let mut rows = match days {
            Some(days) if days.is_empty() || step >= DAY_MS => days,
            _ => {
                // The exact start: the first bucket can begin before it, and
                // the counts have to be those of the list.
                q.from = Some(Timestamp(from));
                count(&q, step).await?
            }
        };

        // A list without an end also shows events of an app whose clock is
        // ahead. They count in the last bucket.
        if !has_end {
            for r in &mut rows {
                r.t = r.t.min(to - 1);
            }
        }

        Ok(Histogram { from, to, step_ms: step, buckets: fold_histogram(from, to, step, &rows) })
    }
}

#[cfg(test)]
mod tests {
    use forge_core::ServiceId;
    use forge_core::analytics::AnalyticsStore;
    use forge_core::logs::{IngestContext, LogLevel, LogPage, SearchLimits, parse_batch};

    use super::*;
    use crate::batcher::tests::{ready, tuning};
    use crate::memory::MemoryStore;

    /// 2024-03-10T12:00:20Z
    const NOW: i64 = 1_710_072_020_000;
    const HOUR: i64 = 3_600_000;

    fn all_of(service: ServiceId) -> LogQuery {
        LogQuery {
            services: vec![service],
            instances: vec![],
            open_nodes: vec![],
            nodes: vec![],
            container: None,
            stack: None,
            source: None,
            levels: vec![],
            filter: None,
            from: None,
            to: None,
            page: LogPage::Older(None),
            limit: 500,
            limits: SearchLimits::default(),
        }
    }

    /// A search over one service's events, one error `ago` ms before now each.
    async fn search(lookback_days: u32, ago: &[i64]) -> (Search, ServiceId) {
        let store = Arc::new(MemoryStore::default());
        let service = ServiceId::new();
        let cx = IngestContext { service_id: service, server_id: None, node_ts: None, now: Timestamp(NOW) };
        let lines = "{\"@t\":\"2024-03-10T12:00:20Z\",\"@mt\":\"failed\",\"@l\":\"Error\"}\n".repeat(ago.len());
        let mut events = parse_batch(&lines, cx).unwrap();

        for (e, ago) in events.iter_mut().zip(ago) {
            e.ts = Timestamp(NOW - ago);
        }

        let analytics = ready(store.clone()).await;
        store.write_logs(&events).await.unwrap();
        let tuning = Tuning { search_max_lookback_days: lookback_days, ..tuning() };

        (Search::new(analytics, watch::channel(tuning).1), service)
    }

    /// The chart, after checking that it counts exactly what the list shows.
    async fn counted(s: &Search, q: LogQuery, expected: u64) -> Histogram {
        let h = s.histogram(q.clone(), Timestamp(NOW)).await.unwrap();
        let total: u64 = h.buckets.iter().flat_map(|b| b.counts.values()).sum();
        assert_eq!(total, s.query(q, Timestamp(NOW)).await.unwrap().len() as u64, "as many as the list");
        assert_eq!(total, expected);
        assert!(h.buckets.len() <= 62, "{}", h.buckets.len());

        h
    }

    #[tokio::test]
    async fn without_a_start_every_event_counts() {
        let (s, svc) = search(0, &[36 * HOUR, 6 * DAY_MS, 6 * DAY_MS + 1]).await;
        let h = counted(&s, all_of(svc), 3).await;
        assert_eq!((h.from, h.to), (NOW - 6 * DAY_MS - NOW % DAY_MS, NOW), "from the day of the first event");

        // Steps of a day and of weeks.
        for days in [59, 400, 3_000] {
            let (s, svc) = search(0, &[HOUR, days * DAY_MS]).await;
            counted(&s, all_of(svc), 2).await;
        }

        let (s, svc) = search(0, &[]).await;
        let h = counted(&s, all_of(svc), 0).await;
        assert_eq!(h.from, NOW - DAY_MS, "an empty day");
    }

    #[tokio::test]
    async fn the_counts_begin_and_end_where_the_list_does() {
        // The half-hour bucket of the start holds an event from before it.
        let (s, svc) = search(0, &[HOUR, 24 * HOUR, 24 * HOUR + 1, 40 * DAY_MS, -5 * HOUR]).await;
        let day = LogQuery { from: Some(Timestamp(NOW - 24 * HOUR)), ..all_of(svc) };
        counted(&s, day.clone(), 3).await;
        counted(&s, LogQuery { to: Some(Timestamp(NOW)), ..day }, 2).await;
        counted(&s, LogQuery { from: Some(Timestamp(NOW - 90 * DAY_MS)), ..all_of(svc) }, 5).await;
        counted(&s, all_of(svc), 5).await;

        let backwards = LogQuery { from: Some(Timestamp(NOW)), to: Some(Timestamp(NOW)), ..all_of(svc) };
        assert!(matches!(s.histogram(backwards, Timestamp(NOW)).await, Err(WorkerError::Invalid { .. })));
    }

    #[tokio::test]
    async fn the_lookback_limits_both() {
        let (s, svc) = search(30, &[HOUR, 10 * DAY_MS, 40 * DAY_MS]).await;
        counted(&s, all_of(svc), 2).await;
        counted(&s, LogQuery { from: Some(Timestamp(0)), ..all_of(svc) }, 2).await;
    }

    #[test]
    fn picks_readable_steps() {
        assert_eq!(histogram_step(3_600_000), 60_000);
        assert_eq!(histogram_step(24 * 3_600_000), 1_800_000);
        assert_eq!(histogram_step(60_000), 1_000);
        assert_eq!(histogram_step(60 * WEEK_MS), WEEK_MS);
        assert_eq!(histogram_step(3_000 * WEEK_MS) % WEEK_MS, 0);
        assert!(3_000 * WEEK_MS / histogram_step(3_000 * WEEK_MS) <= 60, "never more buckets, however old an event is");
    }

    #[test]
    fn folds_buckets() {
        let rows = vec![
            LogBucket { t: 60_000, level: LogLevel::Error, count: 2 },
            LogBucket { t: 60_000, level: LogLevel::Information, count: 5 },
            LogBucket { t: 180_000, level: LogLevel::Error, count: 1 },
            LogBucket { t: 9_999_999, level: LogLevel::Error, count: 1 },
        ];
        let b = fold_histogram(30_000, 240_000, 60_000, &rows);
        assert_eq!(b.len(), 4);
        assert_eq!(b[0].t, 0);
        assert!(b[0].counts.is_empty());
        assert_eq!(b[1].counts[&LogLevel::Information], 5);
        assert_eq!(b[3].counts[&LogLevel::Error], 1);
    }
}
