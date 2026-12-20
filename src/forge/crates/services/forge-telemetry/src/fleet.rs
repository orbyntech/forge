//! Fleet-wide views over many nodes: the connectivity links from the
//! nodes' latest probe runs (`GET /api/v1/connectivity`) and CPU and memory
//! averaged across nodes (`GET /api/v1/metrics/history`).

use std::collections::BTreeMap;
use std::sync::Arc;

use forge_core::ServerId;
use forge_core::analytics::{AnalyticsError, AnalyticsReader, NodeHistory};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::Semaphore;
use tokio::task::JoinSet;

use crate::metrics::ProbeRun;

/// Most points one history answer holds.
pub const MAX_POINTS: i64 = 500;
/// Smallest bucket: the analytics database keeps minutes.
pub const MIN_BUCKET_MS: i64 = 60_000;
/// Node histories read at the same time.
const MAX_CONCURRENT: usize = 8;

/// One measured link: `from` probed `to`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Link {
    pub from: ServerId,
    pub to: ServerId,
    /// The probe reached the peer.
    pub ok: bool,
    /// Average round trip, when the peer answered.
    pub latency_ms: Option<f64>,
    /// When the probe ran, epoch ms.
    pub checked_at: i64,
}

/// The links of each node's latest probe run. Results without a peer id
/// (from before the server recorded one) are left out.
#[must_use]
pub fn links(latest: impl IntoIterator<Item = (ServerId, ProbeRun)>) -> Vec<Link> {
    let mut out = Vec::new();

    for (from, run) in latest {
        let Some(results) = run.results.as_array() else { continue };

        for r in results {
            let Some(to) = r.get("server_id").and_then(Value::as_str).and_then(|s| s.parse().ok()) else {
                continue;
            };

            out.push(Link {
                from,
                to,
                ok: r.get("reachable").and_then(Value::as_bool).unwrap_or(false),
                latency_ms: r.get("latency_ms").and_then(Value::as_f64),
                checked_at: run.t,
            });
        }
    }

    out
}

/// A fleet average at the start of a bucket.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FleetPoint {
    /// Bucket start, epoch ms.
    pub t: i64,
    /// Average CPU use across the nodes' samples, percent.
    pub cpu_pct: f64,
    /// Average memory use across the nodes' samples, percent.
    pub mem_pct: f64,
}

/// A `bucket` query value that is not a bucket width.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum BucketError {
    /// Not a word this endpoint knows, nor a number.
    #[error("bucket must be minute, hour, day or a number of seconds, not `{0}`")]
    Unknown(String),
    /// Zero or negative seconds.
    #[error("bucket must be positive")]
    NotPositive,
}

/// Bucket width in ms for a `bucket` query value: `minute`, `hour`, `day`,
/// a number of seconds, or `None` for the smallest that fits. Always wide
/// enough that `from..to` makes at most [`MAX_POINTS`] points.
pub fn bucket_ms(bucket: Option<&str>, from: i64, to: i64) -> Result<i64, BucketError> {
    let asked = match bucket.map(str::trim) {
        None | Some("" | "auto") => MIN_BUCKET_MS,
        Some("minute") => 60_000,
        Some("hour") => 3_600_000,
        Some("day") => 86_400_000,
        Some(s) => {
            let secs: i64 = s.parse().map_err(|_| BucketError::Unknown(s.to_owned()))?;

            if secs <= 0 {
                return Err(BucketError::NotPositive);
            }

            secs.saturating_mul(1000)
        }
    };

    let span = to.saturating_sub(from).max(1);
    let fit = span.saturating_add(MAX_POINTS - 1) / MAX_POINTS;

    Ok(asked.max(fit).max(MIN_BUCKET_MS))
}

/// Averages the nodes' points into buckets of `bucket` ms from `from`;
/// buckets without samples are left out. Memory is skipped for samples
/// without a total.
#[must_use]
pub fn average(histories: &[NodeHistory], from: i64, to: i64, bucket: i64) -> Vec<FleetPoint> {
    let bucket = bucket.max(1);
    let mut sums: BTreeMap<i64, (f64, u32, f64, u32)> = BTreeMap::new();

    for p in histories.iter().flat_map(|h| &h.points) {
        if p.t < from || p.t > to {
            continue;
        }

        let start = from + (p.t - from) / bucket * bucket;
        let e = sums.entry(start).or_default();
        e.0 += f64::from(p.cpu_avg);
        e.1 += 1;

        if p.mem_total > 0 {
            let pct = p.mem_used as f64 * 100.0 / p.mem_total as f64;
            e.2 += pct;
            e.3 += 1;
        }
    }

    sums.into_iter()
        .map(|(t, (cpu, n, mem, m))| FleetPoint {
            t,
            cpu_pct: round1(cpu / f64::from(n.max(1))),
            mem_pct: round1(mem / f64::from(m.max(1))),
        })
        .collect()
}

fn round1(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Reads node histories from the analytics database for fleet averages.
#[derive(Debug, Clone)]
pub struct FleetMetrics {
    pub analytics: Arc<dyn AnalyticsReader>,
}

impl FleetMetrics {
    /// CPU and memory averaged over `nodes` in `from..=to`, at most
    /// [`MAX_POINTS`] buckets of at least `bucket` ms. A node whose history
    /// cannot be read is left out and logged; when none can be read, the
    /// first error is returned.
    pub async fn history(
        &self,
        nodes: Vec<ServerId>,
        from: i64,
        to: i64,
        bucket: i64,
    ) -> Result<Vec<FleetPoint>, AnalyticsError> {
        let gate = Arc::new(Semaphore::new(MAX_CONCURRENT));
        let mut tasks = JoinSet::new();

        for id in nodes {
            let (gate, analytics) = (gate.clone(), self.analytics.clone());

            tasks.spawn(async move {
                // The semaphore is never closed, so acquiring only waits.
                let _permit = gate.acquire_owned().await;

                (id, analytics.node_history(id, from, to).await)
            });
        }

        let mut histories = Vec::new();
        let mut first_error = None;

        while let Some(joined) = tasks.join_next().await {
            match joined {
                Ok((_, Ok(h))) => histories.push(h),
                Ok((id, Err(e))) => {
                    tracing::warn!(server = %id, error = %e, "could not read a node's history");

                    if first_error.is_none() {
                        first_error = Some(e);
                    }
                }
                Err(e) => tracing::warn!(error = %e, "a node history task failed"),
            }
        }

        if histories.is_empty()
            && let Some(e) = first_error
        {
            return Err(e);
        }

        Ok(average(&histories, from, to, bucket))
    }
}

#[cfg(test)]
mod tests;
