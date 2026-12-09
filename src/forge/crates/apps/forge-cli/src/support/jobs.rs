//! Waiting for jobs to finish, shared by the commands that start jobs.

use std::time::{Duration, Instant};

use serde_json::Value;

use crate::api::Api;
use crate::encode::enc;
use crate::error::{CliError, Exit, Result};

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
