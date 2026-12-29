//! `forge jobs`: list, watch, cancel and retry jobs.

use std::time::{Duration, Instant};

use clap::Subcommand;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col, Format};
use crate::{Global, connect, target};

use crate::support::*;

pub(crate) const JOB_COLS: &[Col] =
    &[("ID", "/id"), ("KIND", "/kind"), ("STATUS", "/status"), ("STEP", "/current_step"), ("ERROR", "/last_error")];

#[derive(Subcommand, Debug)]
pub enum JobsCmd {
    /// Recent jobs.
    List {
        /// Only jobs with this status: queued, running, succeeded, failed or cancelled.
        #[arg(long)]
        status: Option<String>,
        /// Only this workspace's jobs (id).
        #[arg(long)]
        workspace: Option<String>,
        /// Only jobs of this kind, such as `agent.command` or `deploy.rollout`.
        #[arg(long)]
        kind: Option<String>,
        /// Only jobs on this resource, such as `service:<id>` or `server:<id>`.
        #[arg(long)]
        resource: Option<String>,
        /// Only jobs started by this principal, such as `user:<id>`.
        #[arg(long)]
        principal: Option<String>,
        /// Only newer jobs: a duration back from now (`30m`, `12h`, `7d`), a
        /// time such as `2026-11-20T02:00Z`, or epoch milliseconds.
        #[arg(long)]
        since: Option<String>,
        /// Only jobs created before this time (epoch milliseconds): a cursor,
        /// the `created_at` of the last row you have.
        #[arg(long)]
        before: Option<i64>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// One job.
    #[command(alias = "show")]
    Get { job: String },
    /// A job's steps.
    Steps { job: String },
    /// Wait until a job finishes (exit 10 if it failed, 8 on timeout; the job keeps running).
    Wait {
        job: String,
        #[arg(long, default_value_t = 1800)]
        timeout_secs: u64,
    },
    /// Follow a job: print step changes and live output until it finishes
    /// (same exit codes as `wait`).
    Watch {
        job: String,
        #[arg(long, default_value_t = 1800)]
        timeout_secs: u64,
    },
    /// Ask a queued or running job to stop.
    Cancel {
        job: String,
        #[arg(long)]
        yes: bool,
    },
    /// Run a failed or cancelled job again, as a new job with the same kind,
    /// resource and payload. Prints the new job.
    Retry { job: String },
}

/// The server caps one `GET /jobs` request at this many rows.
const JOBS_PER_REQUEST: usize = 500;

/// Follows one job: step changes and new live output go to stderr (they are
/// progress, not the result); the final job is the result on stdout.
pub(crate) async fn watch_job(g: &Global, api: &mut Api, job: &str, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    let mut seen_steps = 0usize;
    let mut printed = 0usize;
    let human = matches!(g.output, Format::Table);

    loop {
        let v = api.get(&format!("/api/v1/jobs/{}", enc(job))).await?;
        let steps = api.get(&format!("/api/v1/jobs/{}/steps", enc(job))).await.unwrap_or(Value::Null);

        for s in steps.as_array().into_iter().flatten().skip(seen_steps) {
            if human {
                crate::errln!(
                    "  step {} {}: {}{}",
                    s["index"],
                    s["name"].as_str().unwrap_or("?"),
                    s["status"].as_str().unwrap_or("?"),
                    s["error"].as_str().map(|e| format!(" ({e})")).unwrap_or_default()
                );
            }

            seen_steps += 1;
        }

        let live = api.get(&format!("/api/v1/jobs/{}/live", enc(job))).await.unwrap_or(Value::Null);
        if let Some(text) = live["output"].as_str() {
            if text.len() < printed {
                printed = 0; // a new operation started: its output begins again
            }

            if human && text.len() > printed {
                crate::errp!("{}", text.get(printed..).unwrap_or_default());
            }

            printed = text.len();
        }

        let status = v["status"].as_str().unwrap_or_default().to_owned();
        if terminal(&status) {
            // JSON mode prints one document: the job on success, else the error.
            if human || status == "succeeded" {
                show(g, &v, None)?;
            }

            return if status == "succeeded" {
                Ok(())
            } else {
                Err(CliError::new(
                    Exit::JobFailed,
                    format!("job {job} {status}: {}", v["last_error"].as_str().unwrap_or("-")),
                )
                .with_code(format!("job_{status}")))
            };
        }

        if Instant::now() >= deadline {
            return Err(CliError::new(
                Exit::Timeout,
                format!("job {job} is still {status}; it keeps running (check with `forge jobs get {job}`)"),
            ));
        }

        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

pub async fn jobs(g: &Global, cmd: JobsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        JobsCmd::List { status, workspace, kind, resource, principal, since, before, paging } => {
            let mut filters = Vec::new();

            for (k, v) in [
                ("status", status),
                ("workspace", workspace),
                ("kind", kind),
                ("resource", resource),
                ("principal", principal),
            ] {
                if let Some(v) = v {
                    filters.push(format!("{k}={}", enc(&v)));
                }
            }

            if let Some(s) = since {
                filters.push(format!("since={}", crate::commands::audit::parse_since(&s)?));
            }

            // The API returns the newest jobs, at most 500 a request: walk
            // the `before` cursor up to the end of the page, then cut it out.
            let page: out::Page = paging.into();

            let path = if filters.is_empty() {
                "/api/v1/jobs".to_owned()
            } else {
                format!("/api/v1/jobs?{}", filters.join("&"))
            };

            let (rows, more) = created_at_pages(&mut api, &path, page.fetch(), JOBS_PER_REQUEST, before).await?;
            out::list(g.output, rows, Some(JOB_COLS), page, if more { out::Total::AtLeast } else { out::Total::Rows });
            Ok(())
        }
        JobsCmd::Get { job } => {
            let v = api.get(&format!("/api/v1/jobs/{}", enc(&job))).await?;
            show(g, &v, None)
        }
        JobsCmd::Steps { job } => {
            let v = api.get(&format!("/api/v1/jobs/{}/steps", enc(&job))).await?;
            show(g, &v, Some(&[("#", "/index"), ("STEP", "/name"), ("STATUS", "/status"), ("ERROR", "/error")]))
        }
        JobsCmd::Wait { job, timeout_secs } => {
            let r = wait_jobs(&mut api, std::slice::from_ref(&job), Duration::from_secs(timeout_secs)).await;
            if let Ok(jobs) = &r {
                show(g, &jobs.first().cloned().unwrap_or(Value::Null), None)?;
            }

            r.map(|_| ())
        }
        JobsCmd::Watch { job, timeout_secs } => watch_job(g, &mut api, &job, Duration::from_secs(timeout_secs)).await,
        JobsCmd::Cancel { job, yes } => {
            confirm(g, yes, &format!("Cancel job {job} on {}?", t.server))?;
            let v = api.post(&format!("/api/v1/jobs/{}/cancel", enc(&job)), &json!({})).await?;
            show(g, &v, None)
        }
        JobsCmd::Retry { job } => {
            let v =
                api.post(&format!("/api/v1/jobs/{}/retry", enc(&job)), &Value::Object(serde_json::Map::new())).await?;
            show(g, &v, Some(JOB_COLS))
        }
    }
}
