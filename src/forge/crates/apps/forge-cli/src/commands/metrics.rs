//! `forge metrics`: CPU and memory of the whole fleet or one cluster over
//! time (`GET /api/v1/metrics/history`). One node's metrics are `forge
//! nodes metrics` and `forge nodes history`.

use clap::Subcommand;
use serde::Serialize;
use serde_json::Value;

use crate::error::{CliError, Result};
use crate::out::{self, Col, Format};
use crate::support::lookup::{cluster_id, enc};
use crate::{Global, connect, target};

use super::audit::parse_time_back;

const COLS: &[Col] = &[("TIME", "/time"), ("CPU %", "/cpu_pct"), ("MEM %", "/mem_pct")];

#[derive(Subcommand, Debug)]
pub enum MetricsCmd {
    /// Average CPU and memory use of the nodes you can see (or of one cluster), at most 500 points.
    History {
        /// Only the nodes of this cluster (id, name or abbreviation).
        #[arg(long)]
        cluster: Option<String>,
        /// Window start: a duration back from now (`30m`, `12h`, `7d`), a time
        /// such as `2026-11-20T02:00Z`, or epoch ms. Default: 24 hours before
        /// `--to`.
        #[arg(long)]
        from: Option<String>,
        /// Window end: like `--from`. Default: now.
        #[arg(long)]
        to: Option<String>,
        /// Point width: `minute`, `hour`, `day` or a number of seconds. Default: picked so the window fits 500 points.
        #[arg(long, value_parser = parse_bucket)]
        bucket: Option<String>,
    },
}

/// A `--bucket` value that is not a point width (the value, lower-cased).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BadBucket(String);

impl std::fmt::Display for BadBucket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "`{}` is not minute, hour, day or a number of seconds", self.0)
    }
}

impl std::error::Error for BadBucket {}

/// `--bucket`: `minute`, `hour`, `day` or a positive number of seconds.
pub(crate) fn parse_bucket(s: &str) -> std::result::Result<String, BadBucket> {
    let s = s.trim().to_ascii_lowercase();

    if matches!(s.as_str(), "minute" | "hour" | "day") || s.parse::<u64>().is_ok_and(|n| n > 0) {
        return Ok(s);
    }

    Err(BadBucket(s))
}

/// The query string of `GET /api/v1/metrics/history` (values already resolved).
pub(crate) fn history_query(cluster: Option<&str>, from: Option<i64>, to: Option<i64>, bucket: Option<&str>) -> String {
    let mut q = Vec::new();

    if let Some(c) = cluster {
        q.push(format!("cluster={}", enc(c)));
    }

    if let Some(f) = from {
        q.push(format!("from={f}"));
    }

    if let Some(t) = to {
        q.push(format!("to={t}"));
    }

    if let Some(b) = bucket {
        q.push(format!("bucket={}", enc(b)));
    }

    if q.is_empty() { "/api/v1/metrics/history".to_owned() } else { format!("/api/v1/metrics/history?{}", q.join("&")) }
}

/// A table row of `forge metrics history`.
#[derive(Serialize)]
struct Row<'a> {
    time: &'a Value,
    cpu_pct: Option<f64>,
    mem_pct: Option<f64>,
}

/// Points as table rows: the time under a time key, percentages rounded.
fn rows(v: &Value) -> Result<Vec<Value>> {
    let pct = |x: &Value| x.as_f64().map(|p| (p * 10.0).round() / 10.0);

    v["points"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|p| {
            Ok(serde_json::to_value(Row { time: &p["t"], cpu_pct: pct(&p["cpu_pct"]), mem_pct: pct(&p["mem_pct"]) })?)
        })
        .collect()
}

pub async fn run(g: &Global, cmd: MetricsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        MetricsCmd::History { cluster, from, to, bucket } => {
            let cluster = match cluster {
                Some(c) => Some(cluster_id(&mut api, &c).await?),
                None => None,
            };

            let from = from.map(|f| parse_time_back("--from", &f)).transpose()?;
            let to = to.map(|f| parse_time_back("--to", &f)).transpose()?;

            if from.zip(to).is_some_and(|(f, t)| f >= t) {
                return Err(CliError::usage("--from must be before --to"));
            }

            let v = api.get(&history_query(cluster.as_deref(), from, to, bucket.as_deref())).await?;

            if g.output != Format::Table {
                out::result(g.output, &v, None);

                return Ok(());
            }

            out::result(g.output, &Value::Array(rows(&v)?), Some(COLS));
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests;
