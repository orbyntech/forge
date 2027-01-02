//! One heartbeat: report, long-poll and the container and stack state pushes.

use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use forge_proto::messages::{CommandResult, Heartbeat, HeartbeatResponse};
use forge_proto::paths;
use prost::Message;

use super::{Agent, CONTAINER_CHECK_GAP, CONTAINER_POLL, MAX_RESULTS, STACK_PUSH_GAP, jitter};

impl Agent {
    /// One heartbeat round trip. Returns how long to wait before the next one.
    pub async fn heartbeat(&mut self) -> anyhow::Result<Duration> {
        while let Ok(r) = self.background.1.try_recv() {
            self.pending_results.push(r);
            self.recheck_containers.store(true, Ordering::Relaxed);
        }

        let results: Vec<CommandResult> = std::mem::take(&mut self.pending_results);
        let containers = self.poll_containers().await;

        let (stack_states, app_states, package_states) = if self.container_check_due() {
            let packages = crate::service::packages::poll(&self.watched_packages, self.package_push).await;

            (self.poll_stack_states().await, self.poll_app_states().await, packages)
        } else {
            (None, None, None)
        };

        let (stack_states, stack_hash) = stack_states.unzip();
        let (app_states, app_hash) = app_states.unzip();
        let (package_states, package_hash) = package_states.unzip();
        let container_exits = self.poll_container_exits().await;
        let last_exit = container_exits.last().map(|e| e.at_ms);
        let session_commands = self.poll_session_commands().await;
        let last_command = session_commands.last().map(|c| (c.run.clone(), c.seq));
        let (unit_states, unit_hash) = crate::health::units::poll(self.unit_push).await.unzip();
        let mut metrics = self.sampler.sample().await;
        let now = crate::telemetry::node_analytics::now_ms();

        if let Some(a) = &mut self.analytics {
            a.ensure_started();
            a.record_node(&metrics, now).await;

            if let Some(t) = &containers {
                self.container_ack = a.record_containers(t, now).await;
            }
        }

        // History, top processes and container data go to the spool; the
        // heartbeat keeps the live sample only.
        metrics.top_processes.clear();
        let spool = self.analytics.as_ref().map(crate::telemetry::node_analytics::NodeAnalytics::status);
        let hb = Heartbeat {
            agent_version: crate::VERSION.into(),
            uptime_secs: self.started.elapsed().as_secs(),
            rss_bytes: current_rss(),
            results: results.clone(),
            metrics: Some(metrics),
            progress: crate::progress::drain(),
            streaming: crate::progress::active(),
            health: {
                // Checks with vault headers ask Forge over the same identity.
                self.health.set_control(self.link.endpoint(), self.link.tls());
                self.health.ensure_started();
                self.health.drain()
            },
            container_logs: None,
            spool,
            pinned_server_keys: self.pins.fingerprints(),
            stack_states,
            app_states,
            unit_states,
            container_exits,
            session_commands,
            package_states,
        };

        let body = match self.link.request(http::Method::POST, paths::HEARTBEAT, hb.encode_to_vec()).await {
            Ok(b) => b,
            Err(e) => {
                // Keep results for the next attempt (bounded).
                self.pending_results = results;
                self.pending_results.truncate(MAX_RESULTS);

                return Err(e);
            }
        };

        // Only a delivered push counts: a failed heartbeat resends it
        let sent_at = Instant::now();

        if let Some(h) = stack_hash {
            self.stack_push = (h, Some(sent_at));
        }

        if let Some(h) = app_hash {
            self.app_push = (h, Some(sent_at));
        }

        if let Some(at) = last_exit {
            self.exits_after = at;
        }

        if let Some(at) = last_command {
            self.commands_after = at;
        }

        if let Some(h) = unit_hash {
            self.unit_push = Some((h, sent_at));
        }

        if let Some(h) = package_hash {
            self.package_push = Some((h, sent_at));
        }

        let resp = HeartbeatResponse::decode(body.as_slice())?;
        if let Some(c) = &resp.container_telemetry {
            self.containers = Some(c.clone());
        }

        if let Some(w) = &resp.watched_packages {
            self.watched_packages.clone_from(&w.packages);
        }

        if let Some(signed) = &resp.server_keys {
            self.apply_server_keys(signed).await;
        }

        if let Some(a) = &mut self.analytics {
            let cfg = resp.analytics.map(|mut c| {
                c.url = crate::link::analytics_url(self.link.endpoint(), &c.url, c.port);
                c
            });
            a.apply(cfg.as_ref());
        }

        for cmd in &resp.commands {
            if let Some(result) = self.handle(cmd).await {
                self.pending_results.push(result);
            }
        }

        self.pending_results.truncate(MAX_RESULTS);

        if resp.renew_certificate
            && let Err(e) = self.renew().await
        {
            tracing::warn!(error = %e, "certificate renewal failed; will retry");
        }

        // Report results immediately; otherwise follow the server's pacing.
        if !self.pending_results.is_empty() || crate::progress::active() {
            return Ok(Duration::ZERO);
        }

        Ok(jitter(Duration::from_secs(u64::from(resp.next_interval_secs))))
    }

    /// Whether to ask Docker for the containers' states with this heartbeat:
    /// after a command that may have changed them, else at most every
    /// [`CONTAINER_CHECK_GAP`]. Listing containers costs Docker a good part
    /// of a second of CPU time, and heartbeats follow each other closely
    /// while somebody watches the node (D-342).
    ///
    /// After such a command the next push goes out even when nothing looks
    /// different: the server records the command's answer too, and the
    /// answer may be older than what was pushed before it.
    fn container_check_due(&mut self) -> bool {
        let now = self.started.elapsed();
        let changed = self.recheck_containers.swap(false, Ordering::Relaxed);
        let due = check_due(self.containers_checked, now, changed);

        if changed {
            self.stack_push.0 = 0;
            self.app_push.0 = 0;
        }

        if due {
            self.containers_checked = Some(now);
        }

        due
    }

    /// The compose container rows to push with this heartbeat and their
    /// hash, when they changed since the last delivered push or that push is
    /// a minute old. The caller records the hash once the heartbeat succeeds.
    async fn poll_stack_states(&mut self) -> Option<(forge_proto::messages::StackStates, u64)> {
        let (states_json, h) = poll_states(crate::helper::HelperRequest::StackStates {}, self.stack_push).await?;

        Some((forge_proto::messages::StackStates { states_json }, h))
    }

    /// The native service container rows to push with this heartbeat and
    /// their hash, on the same terms as [`Self::poll_stack_states`] (D-177).
    async fn poll_app_states(&mut self) -> Option<(forge_proto::messages::AppStates, u64)> {
        let (states_json, h) = poll_states(crate::helper::HelperRequest::AppStates {}, self.app_push).await?;

        Some((forge_proto::messages::AppStates { states_json, names: true }, h))
    }

    /// Containers that ended by themselves since the last delivered push.
    async fn poll_container_exits(&self) -> Vec<forge_proto::messages::ContainerExit> {
        ask_helper(crate::helper::HelperRequest::ContainerExits { after_ms: self.exits_after }).await
    }

    /// Commands of terminals Forge opened, not delivered yet (D-325).
    async fn poll_session_commands(&self) -> Vec<forge_proto::messages::SessionCommand> {
        let (run, after) = self.commands_after.clone();

        ask_helper(crate::helper::HelperRequest::SessionCommands { run, after }).await
    }

    /// Asks the helper for container lines and samples, acknowledging the
    /// batch the spool holds. Nothing when the helper is not running or
    /// cannot collect (no Docker, Windows): collection is best effort.
    async fn poll_containers(&mut self) -> Option<crate::telemetry::container_telemetry::TelemetryResponse> {
        use crate::telemetry::container_telemetry::{TelemetryRequest, TelemetryResponse};

        let conf = self.containers.clone()?;

        if cfg!(not(unix)) || !tokio::fs::try_exists(crate::helper::SOCKET).await.unwrap_or(false) {
            return None;
        }

        let req = crate::helper::HelperRequest::ContainerTelemetry {
            telemetry: TelemetryRequest {
                enabled: conf.enabled,
                exclude: conf.exclude,
                log_apps: conf.per_service.then_some(conf.apps),
                adopted: conf.adopted.into_iter().map(|a| (a.container, a.app)).collect(),
                ack: std::mem::take(&mut self.container_ack),
            },
        };
        let r = crate::helper::call(&req, CONTAINER_POLL).await;
        let data = match (r.ok, r.data) {
            (true, Some(d)) => d,
            _ => {
                tracing::debug!(error = ?r.error, "container telemetry unavailable");
                return None;
            }
        };

        match serde_json::from_value::<TelemetryResponse>(data) {
            Ok(t) => Some(t),
            Err(e) => {
                tracing::warn!(error = %e, "unreadable container telemetry from the helper");
                None
            }
        }
    }
}

/// See [`Agent::container_check_due`]; both times count from the agent's start.
fn check_due(last: Option<Duration>, now: Duration, changed: bool) -> bool {
    changed || last.is_none_or(|at| now.saturating_sub(at) >= CONTAINER_CHECK_GAP)
}

/// A list from the helper. Empty without a helper or from one that does not
/// know the request: this is best effort.
async fn ask_helper<T: serde::de::DeserializeOwned>(req: crate::helper::HelperRequest) -> Vec<T> {
    if cfg!(not(unix)) || !tokio::fs::try_exists(crate::helper::SOCKET).await.unwrap_or(false) {
        return Vec::new();
    }

    let r = crate::helper::call(&req, CONTAINER_POLL).await;

    let Some(data) = r.data.filter(|_| r.ok) else {
        tracing::debug!(error = ?r.error, "the helper has no answer");
        return Vec::new();
    };

    serde_json::from_value(data).unwrap_or_else(|e| {
        tracing::warn!(error = %e, "unreadable answer from the helper");
        Vec::new()
    })
}

/// Resident set size of this process, in bytes.
fn current_rss() -> u64 {
    use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};
    let Ok(pid) = sysinfo::get_current_pid() else { return 0 };
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[pid]), true, ProcessRefreshKind::nothing().with_memory());

    sys.process(pid).map_or(0, sysinfo::Process::memory)
}

/// Asks the helper for container rows (`req`) and returns them with their
/// hash when they changed since `last` (hash, when pushed) and the push gap
/// has passed, or when `last` is due to be said again. `None` without a helper, or when it cannot answer.
async fn poll_states(req: crate::helper::HelperRequest, last: (u64, Option<Instant>)) -> Option<(String, u64)> {
    if cfg!(not(unix)) || !tokio::fs::try_exists(crate::helper::SOCKET).await.unwrap_or(false) {
        return None;
    }

    if last.1.is_some_and(|at| at.elapsed() < STACK_PUSH_GAP) {
        return None;
    }

    let r = crate::helper::call(&req, CONTAINER_POLL).await;

    let Some(data) = r.data.filter(|_| r.ok) else {
        tracing::debug!(error = ?r.error, "container states unavailable");
        return None;
    };

    let states_json = data.to_string();
    let h =
        states_json.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3));

    crate::health::units::due(last.1.map(|at| (last.0, at)), h).then_some((states_json, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containers_are_checked_after_a_change_and_now_and_then() {
        let s = Duration::from_secs;
        assert!(check_due(None, s(0), false), "the first heartbeat");
        assert!(!check_due(Some(s(100)), s(101), false), "a watched node's next heartbeat");
        assert!(check_due(Some(s(100)), s(101), true), "a command may have changed them");
        assert!(check_due(Some(s(100)), s(100) + CONTAINER_CHECK_GAP, false));
    }
}
