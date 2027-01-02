//! Following a deployment until it ends (`--wait`, `status --follow`).

use std::time::{Duration, Instant};

use serde_json::{Value, json};

use super::{DEPLOYMENT_COLS, WaitArgs, print_plan};
use crate::Global;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Format};
use crate::support::lookup::enc;

pub(super) fn terminal(state: &str) -> bool {
    matches!(state, "succeeded" | "failed" | "aborted" | "rolled_back")
}

/// Follows a deployment, printing its events, until it ends. Ok when the
/// release went live.
pub(super) async fn follow(g: &Global, api: &mut crate::api::Api, id: &str, timeout: Duration) -> Result<()> {
    let deadline = Instant::now() + timeout;
    let mut after = 0i64;
    let mut last_state = String::new();

    loop {
        let events = api.get(&format!("/api/v1/deployments/{}/events?after={after}", enc(id))).await?;

        for e in events.as_array().into_iter().flatten() {
            after = after.max(e["seq"].as_i64().unwrap_or(after));

            if g.output == Format::Table {
                let level = e["level"].as_str().unwrap_or("info");
                let mark = match level {
                    "error" => "✗",
                    "warn" => "!",
                    _ => "·",
                };

                crate::errln!("{mark} {}", e["message"].as_str().unwrap_or_default());
            }
        }

        let d = api.get(&format!("/api/v1/deployments/{}", enc(id))).await?;
        let state = d["state"].as_str().unwrap_or_default().to_owned();
        if state != last_state && state == "awaiting_approval" && g.output == Format::Table {
            crate::errln!("! waiting for approval: forge deploy approve {id}");
        }

        last_state.clone_from(&state);

        if terminal(&state) {
            let summary = json!({
                "id": d["id"], "service": d["service"], "release_number": d["release_number"],
                "state": d["state"], "error": d["error"],
            });
            out::result(g.output, &summary, Some(DEPLOYMENT_COLS));

            if state == "succeeded" {
                return Ok(());
            }

            let why = d["error"].as_str().unwrap_or(&state).to_owned();

            let failed = CliError::new(Exit::JobFailed, format!("the deployment ended {state}: {why}"));

            return Err(super::rollback::after(api, &d, failed, timeout).await);
        }

        if Instant::now() >= deadline {
            return Err(CliError::new(
                Exit::Timeout,
                format!("the deployment is still {state}; follow it with `forge deploy status {id} --follow`"),
            ));
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// After a start: the plan, then either the deployment or the rollout.
pub(super) async fn started(g: &Global, api: &mut crate::api::Api, v: &Value, wait: &WaitArgs) -> Result<()> {
    let id = v.pointer("/deployment/id").and_then(Value::as_str).unwrap_or_default().to_owned();

    if !wait.wait {
        out::result(g.output, &v["deployment"], Some(DEPLOYMENT_COLS));
        super::notes::warn(g, &v["plan"]);

        return Ok(());
    }

    if g.output == Format::Table {
        print_plan(g.output, &v["plan"]);
        crate::errln!("\nDeployment {id}");
    }

    follow(g, api, &id, Duration::from_secs(wait.timeout.max(1) * 60)).await
}
