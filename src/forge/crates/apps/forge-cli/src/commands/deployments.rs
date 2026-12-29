//! `forge deployments`: the workspace's deployments feed, newest first, and
//! its counts over time (`GET /deployments`, `GET /deployments/stats`).
//! Starting and steering one rollout is `forge deploy`.

use clap::{Subcommand, ValueEnum};
use serde_json::Value;

use crate::error::Result;
use crate::out::{self, Col};
use crate::support::*;
use crate::{Global, connect, target};

/// The server caps one `GET /deployments` request at this many rows.
const PER_REQUEST: usize = 200;

const FEED_COLS: &[Col] = &[
    ("ID", "/id"),
    ("TARGET", "/target"),
    ("SOURCE", "/source"),
    ("RELEASE", "/release"),
    ("STATUS", "/status"),
    ("KIND", "/kind"),
    ("BY", "/principal"),
    ("CREATED (UTC)", "/created"),
];

const STATS_COLS: &[Col] =
    &[("BUCKET (UTC)", "/bucket"), ("TOTAL", "/total"), ("FAILED", "/failed"), ("ROLLED BACK", "/rolled_back")];

/// The width of a `stats` bucket.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Bucket {
    Hour,
    Day,
}

impl Bucket {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "hour",
            Self::Day => "day",
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum DeploymentsCmd {
    /// Deploys of every service and stack you can see, newest first:
    /// release rollouts and manual, webhook, stack and tag-watch deploys.
    List {
        /// Only services in this project (id).
        #[arg(long)]
        project: Option<String>,
        /// Only services in this environment (id).
        #[arg(long)]
        environment: Option<String>,
        /// Only this service (id).
        #[arg(long)]
        service: Option<String>,
        /// Only newer deployments: a duration back from now (`30m`, `12h`,
        /// `7d`), a time such as `2026-11-20T02:00Z`, or epoch milliseconds.
        #[arg(long)]
        since: Option<String>,
        /// Only deployments created before this time (epoch milliseconds): a
        /// cursor, the `created_at` of the last row you have.
        #[arg(long)]
        before: Option<i64>,
        /// The workspace (id; default: the server's).
        #[arg(long)]
        workspace: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Deployments, failures and rollbacks per hour or day (at most 200
    /// buckets).
    Stats {
        /// Start of the window: a duration back from now (`48h`, `30d`), a time
        /// such as `2026-11-20T02:00Z`, or epoch milliseconds (default: 48 hours for `hour`, 30 days for `day`).
        #[arg(long)]
        since: Option<String>,
        /// The bucket width.
        #[arg(long, value_enum, default_value_t = Bucket::Day)]
        bucket: Bucket,
        /// Only services in this project (id).
        #[arg(long)]
        project: Option<String>,
        /// Only services in this environment (id).
        #[arg(long)]
        environment: Option<String>,
        /// The workspace (id; default: the server's).
        #[arg(long)]
        workspace: Option<String>,
    },
}

/// `2026-11-14 18:20` (UTC) from epoch milliseconds.
fn minute(ms: Option<i64>) -> String {
    let Some(t) = ms.and_then(|ms| time::OffsetDateTime::from_unix_timestamp(ms / 1000).ok()) else {
        return "-".into();
    };

    format!("{:04}-{:02}-{:02} {:02}:{:02}", t.year(), u8::from(t.month()), t.day(), t.hour(), t.minute())
}

/// `?k=v&…` from the flags given (empty when none).
fn query(pairs: Vec<(&str, Option<String>)>) -> String {
    let q: Vec<String> = pairs.into_iter().filter_map(|(k, v)| v.map(|v| format!("{k}={}", enc(&v)))).collect();

    if q.is_empty() { String::new() } else { format!("?{}", q.join("&")) }
}

/// Readable columns for the table (JSON keeps the raw fields).
fn feed_rows(rows: &mut [Value]) {
    for r in rows {
        r["target"] = Value::from(target_of(r));
        r["created"] = Value::from(minute(r["created_at"].as_i64()));
    }
}

/// `web` for a service, `stack shop` for a stack; a deleted one shows its
/// id's start and `(deleted)`.
fn target_of(r: &Value) -> String {
    let (prefix, name, id) = if r["stack_id"].is_string() {
        ("stack ", &r["stack_name"], &r["stack_id"])
    } else {
        ("", &r["service_name"], &r["service_id"])
    };

    match name.as_str() {
        Some(n) => format!("{prefix}{n}"),
        None => format!("{prefix}{} (deleted)", id.as_str().unwrap_or("?").chars().take(8).collect::<String>()),
    }
}

pub async fn run(g: &Global, cmd: DeploymentsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        DeploymentsCmd::List { project, environment, service, since, before, workspace, paging } => {
            let since = since.map(|s| crate::commands::audit::parse_since(&s)).transpose()?;
            let q = query(vec![
                ("workspace", workspace),
                ("project", project),
                ("environment", environment),
                ("service", service),
                ("since", since.map(|s| s.to_string())),
            ]);

            let page: out::Page = paging.into();
            let path = format!("/api/v1/deployments{q}");
            let (mut rows, more) = created_at_pages(&mut api, &path, page.fetch(), PER_REQUEST, before).await?;

            if g.output == out::Format::Table {
                feed_rows(&mut rows);
            }

            out::list(g.output, rows, Some(FEED_COLS), page, if more { out::Total::AtLeast } else { out::Total::Rows });
            Ok(())
        }
        DeploymentsCmd::Stats { since, bucket, project, environment, workspace } => {
            let since = since.map(|s| crate::commands::audit::parse_since(&s)).transpose()?;
            let q = query(vec![
                ("bucket", Some(bucket.as_str().to_owned())),
                ("since", since.map(|s| s.to_string())),
                ("project", project),
                ("environment", environment),
                ("workspace", workspace),
            ]);
            let mut v = api.get(&format!("/api/v1/deployments/stats{q}")).await?;

            if g.output != out::Format::Table {
                return show(g, &v, None);
            }

            let mut rows = rows_of(v["buckets"].take());

            for b in &mut rows {
                b["bucket"] = Value::from(minute(b["t"].as_i64()));
            }

            show(g, &Value::Array(rows), Some(STATS_COLS))
        }
    }
}

#[cfg(test)]
mod tests;
