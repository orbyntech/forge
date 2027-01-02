//! How long the container of a service may take to stop, which a job adds to
//! its wait for the node (D-320).

use std::time::Duration;

use forge_core::ServerId;
use forge_core::model::Service;
use forge_jobs::StepError;
use serde_json::Value;

use super::AppJob;

fn retry(e: impl std::fmt::Display) -> StepError {
    StepError::Retryable(e.to_string())
}

/// The stop timeout in a service's or release's `spec`, in seconds.
fn stop_secs(spec: &Value) -> u64 {
    spec.get("stop_timeout_secs").and_then(Value::as_u64).unwrap_or(0)
}

/// Whether `action` stops a running copy.
fn stops(action: &str) -> bool {
    matches!(action, "deploy" | "stop" | "restart" | "remove" | "retire")
}

impl AppJob {
    /// How long to wait for `action` on `server`: `base`, and for an action
    /// that stops a copy the longest stop timeout of the copies there. A copy
    /// keeps the one of the release it runs, whatever the settings say now.
    pub(super) async fn wait_with_stop(
        &self,
        app: &Service,
        server: ServerId,
        action: &str,
        base: Duration,
    ) -> Result<Duration, StepError> {
        if !stops(action) {
            return Ok(base);
        }

        let mut secs = stop_secs(&app.spec);

        for row in self.deploys.list_slots(app.id).await.map_err(retry)?.iter().filter(|r| r.server_id == server) {
            let release = self.releases.release_by_number(app.id, row.release_number).await.map_err(retry)?;
            secs = secs.max(release.map_or(0, |r| stop_secs(&r.spec)));
        }

        Ok(base + Duration::from_secs(secs))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_stop_timeout_is_read_from_a_spec() {
        assert_eq!(stop_secs(&json!({ "stop_timeout_secs": 300 })), 300);
        assert_eq!(stop_secs(&json!({ "image": "nginx" })), 0);
    }

    #[test]
    fn only_actions_that_stop_a_copy_wait_for_it() {
        assert!(["deploy", "stop", "restart", "remove", "retire"].into_iter().all(stops));
        assert!(!["start", "status", "logs", "follow", "prepare", "probe"].into_iter().any(stops));
    }
}
