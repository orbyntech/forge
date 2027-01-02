//! Log lines for analytics work that takes long or much memory, so that a
//! burst on the server can be explained afterwards. They name the kind of
//! work and figures, never the search text, SQL or an engine's message.

use forge_analytics_proto::{Reply, Request, Response};
use forge_core::analytics_sql::SqlOutcome;
use forge_core::logs::LogQuery;
use forge_core::{Clock, Timestamp};

/// Work that takes this long is logged.
const SLOW_MS: i64 = 1_000;
/// So is work during which the worker's memory grew by this much, and memory
/// that grew by it from one usage sample to the next.
const GREW_MIB: u64 = 64;
const MIB: u64 = 1024 * 1024;
const HOUR_MS: i64 = 3_600_000;

/// What a request is called in the log, and the hours it covers. `None` for
/// everything that does not read much.
fn describe(req: &Request) -> Option<(&'static str, Option<i64>)> {
    let hours = |from: i64, to: i64| Some(to.saturating_sub(from) / HOUR_MS);
    let window = |q: &LogQuery, now: i64| q.from.and_then(|f| hours(f.0, q.to.map_or(now, |t| t.0)));

    Some(match req {
        Request::NodeHistory { from, to, .. } => ("node_history", hours(*from, *to)),
        Request::NodeReport { from, to, .. } => ("node_report", hours(*from, *to)),
        Request::ContainerHistory { from, to, .. } => ("container_history", hours(*from, *to)),
        Request::QueryLogs { query, now } => ("log_search", window(query, now.0)),
        Request::LogHistogram { query, now } => ("log_histogram", window(query, now.0)),
        Request::LogValues { query, now, .. } => ("log_values", window(query, now.0)),
        Request::PurgeLogs(_) => ("log_purge", None),
        Request::LogServices => ("log_services", None),
        Request::Storage => ("storage", None),
        Request::RunSql(_) => ("sql", None),
        _ => return None,
    })
}

/// The rows an answer has or stands for.
fn rows(reply: &Reply) -> Option<u64> {
    Some(match reply {
        Reply::NodeHistory(h) => h.points.len() as u64,
        Reply::NodeReport(r) => r.history.points.len() as u64,
        Reply::ContainerHistory(h) => h.containers.len() as u64,
        Reply::Logs(l) => l.len() as u64,
        Reply::Histogram(h) => h.buckets.iter().flat_map(|b| b.counts.values()).sum(),
        Reply::Values(v) => v.events + v.missing,
        Reply::Purged { rows } => *rows,
        Reply::LogServices(s) => s.len() as u64,
        Reply::Sql(SqlOutcome::Rows(r)) => r.rows.len() as u64,
        Reply::Sql(SqlOutcome::WouldDelete { rows, .. } | SqlOutcome::Deleted { rows, .. }) => *rows,
        _ => return None,
    })
}

/// The memory this process uses, in MiB; `None` without `/proc`.
pub async fn memory_mib() -> Option<u64> {
    let status = tokio::fs::read_to_string("/proc/self/status").await.ok()?;
    let kib = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.split_whitespace().next()?;

    Some(kib.parse::<u64>().ok()? * 1024 / MIB)
}

/// How much `after` is above `before`, when that is worth a line.
fn grew(before: Option<u64>, after: Option<u64>) -> bool {
    after.zip(before).is_some_and(|(after, before)| after >= before.saturating_add(GREW_MIB))
}

/// One piece of work being measured. Work that is dropped halfway, because
/// forge-server gave up, is not logged.
#[derive(Debug)]
pub struct Cost<'a> {
    clock: &'a dyn Clock,
    kind: &'static str,
    window_hours: Option<i64>,
    started: Timestamp,
    before: Option<u64>,
}

impl<'a> Cost<'a> {
    /// Starts measuring, when `req` is of a kind that can be expensive.
    pub async fn of(clock: &'a dyn Clock, req: &Request) -> Option<Self> {
        let (kind, window_hours) = describe(req)?;

        Some(Self { window_hours, ..Self::start(clock, kind).await })
    }

    /// Starts measuring work called `kind`.
    pub async fn start(clock: &'a dyn Clock, kind: &'static str) -> Self {
        Self { clock, kind, window_hours: None, started: clock.now(), before: memory_mib().await }
    }

    /// Logs the request if it was expensive.
    pub async fn answered(self, r: &Response) {
        self.done(r.as_ref().ok().and_then(rows), r.is_err()).await;
    }

    /// Logs the work if it was expensive. Other work at the same time counts
    /// into the memory as well.
    pub async fn done(self, rows: Option<u64>, failed: bool) {
        let ms = self.clock.now().0 - self.started.0;
        let after = memory_mib().await;

        if ms < SLOW_MS && !grew(self.before, after) {
            return;
        }

        tracing::info!(
            kind = self.kind,
            ms,
            window_hours = self.window_hours,
            rows,
            failed,
            memory_before_mib = self.before,
            memory_mib = after,
            "expensive analytics query"
        );
    }
}

/// Watches the memory between queries: background jobs, ingest and what the
/// engine keeps cached show up here.
#[derive(Debug, Default)]
pub struct MemoryWatch(Option<u64>);

impl MemoryWatch {
    /// Takes a sample and logs a jump since the last one.
    pub async fn sample(&mut self) {
        let now = memory_mib().await;

        if grew(self.0, now) {
            tracing::info!(memory_before_mib = self.0, memory_mib = now, "the analytics worker's memory grew");
        }

        self.0 = now;
    }
}

#[cfg(test)]
mod tests;
