use clap::Parser;
use serde_json::json;

use super::{MetricsCmd, history_query, parse_bucket, rows};
use crate::{Cli, Cmd};

#[test]
fn history_parses_its_flags() {
    let parsed = Cli::try_parse_from([
        "forge",
        "metrics",
        "history",
        "--cluster",
        "lab",
        "--from",
        "7d",
        "--to",
        "1h",
        "--bucket",
        "HOUR",
    ])
    .map(|c| c.cmd);

    let (cluster, from, to, bucket) = match parsed {
        Ok(Cmd::Metrics(MetricsCmd::History { cluster, from, to, bucket })) => (cluster, from, to, bucket),
        other => panic!("{other:?}"),
    };

    assert_eq!(cluster.as_deref(), Some("lab"));
    assert_eq!((from.as_deref(), to.as_deref()), (Some("7d"), Some("1h")));
    assert_eq!(bucket.as_deref(), Some("hour"));
    assert!(Cli::try_parse_from(["forge", "metrics", "history", "--bucket", "week"]).is_err());
}

#[test]
fn buckets_are_words_or_seconds() {
    assert_eq!(parse_bucket("Hour").ok().as_deref(), Some("hour"));
    assert_eq!(parse_bucket("300").ok().as_deref(), Some("300"));
    assert!(parse_bucket("0").is_err());
    assert!(parse_bucket("week").is_err());
}

#[test]
fn the_query_has_only_what_was_given() {
    assert_eq!(history_query(None, None, None, None), "/api/v1/metrics/history");
    assert_eq!(
        history_query(Some("c1"), Some(1), Some(2), Some("hour")),
        "/api/v1/metrics/history?cluster=c1&from=1&to=2&bucket=hour"
    );
}

#[test]
fn points_become_rounded_rows() {
    let v = json!({ "points": [{ "t": 1_765_000_000_000_i64, "cpu_pct": 12.345, "mem_pct": 40.0 }] });

    assert_eq!(rows(&v).ok(), Some(vec![json!({ "time": 1_765_000_000_000_i64, "cpu_pct": 12.3, "mem_pct": 40.0 })]));
}
