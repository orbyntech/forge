//! `forge jobs`: list, watch and cancel jobs.

use std::time::{Duration, Instant};

use clap::Subcommand;
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col, Format};
use crate::{Global, connect, target};

use super::*;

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
}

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

/// Waits for jobs to finish; prints nothing. `Err` with exit 10 when one
/// failed or was cancelled, 8 on timeout (the jobs keep running).
pub(crate) async fn wait_jobs(api: &mut Api, ids: &[String], timeout: Duration) -> Result<Vec<Value>> {
    let deadline = Instant::now() + timeout;
    let mut delay = Duration::from_millis(500);
    let mut done: Vec<Option<Value>> = vec![None; ids.len()];

    loop {
        for (i, id) in ids.iter().enumerate() {
            if done[i].is_none() {
                let v = api.get(&format!("/api/v1/jobs/{}", enc(id))).await?;
                if terminal(v["status"].as_str().unwrap_or_default()) {
                    done[i] = Some(v);
                }
            }
        }

        if done.iter().all(Option::is_some) {
            let jobs: Vec<Value> = done.into_iter().flatten().collect();
            if let Some(bad) = jobs.iter().find(|j| j["status"] != "succeeded") {
                let status = bad["status"].as_str().unwrap_or("failed");
                return Err(CliError::new(
                    Exit::JobFailed,
                    format!(
                        "job {} {status}: {}",
                        bad["id"].as_str().unwrap_or("?"),
                        bad["last_error"].as_str().unwrap_or("-")
                    ),
                )
                .with_code(format!("job_{status}")));
            }

            return Ok(jobs);
        }

        if Instant::now() >= deadline {
            let pending: Vec<&str> =
                ids.iter().zip(&done).filter(|(_, d)| d.is_none()).map(|(id, _)| id.as_str()).collect();
            return Err(CliError::new(
                Exit::Timeout,
                format!("still running: {}; they keep running (check with `forge jobs get <id>`)", pending.join(", ")),
            ));
        }

        tokio::time::sleep(delay).await;
        delay = (delay * 2).min(Duration::from_secs(5));
    }
}

pub(crate) fn terminal(status: &str) -> bool {
    matches!(status, "succeeded" | "failed" | "cancelled")
}

pub async fn jobs(g: &Global, cmd: JobsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        JobsCmd::List { status, workspace, paging } => {
            // The API returns the newest `limit` jobs: ask for every row up
            // to the end of the page, then cut the page out.
            let page: out::Page = paging.into();
            let fetch = page.fetch().unwrap_or(10_000);
            let mut path = format!("/api/v1/jobs?limit={fetch}");

            for (k, v) in [("status", status), ("workspace", workspace)] {
                if let Some(v) = v {
                    path.push_str(&format!("&{k}={}", enc(&v)));
                }
            }

            let rows = rows_of(api.get(&path).await?);
            let more = rows.len() >= fetch;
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
    }
}
