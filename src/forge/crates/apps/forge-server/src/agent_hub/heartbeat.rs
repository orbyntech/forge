//! The heartbeat: records what an agent reports, holds the request until
//! there is work and answers with commands and collection settings.

use std::time::Duration;

use axum::body::Bytes;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::Response;
use forge_activity::NodeChange;
use forge_core::ServerId;
use forge_core::model::AgentStatus;
use forge_core::ports::ServerRepository;
use forge_proto::messages::{ContainerTelemetryConfig, Heartbeat, HeartbeatResponse};
use prost::Message;

use super::AgentPeer;
use super::handlers::{authenticated_server, proto, reject};
use crate::state::AppState;

const MAX_COMMANDS_PER_RESPONSE: usize = 16;

pub(super) async fn heartbeat(
    State(state): State<AppState>,
    Extension(peer): Extension<AgentPeer>,
    Extension(peer_addr): Extension<super::PeerAddr>,
    body: Bytes,
) -> Response {
    let server = match authenticated_server(&state, &peer).await {
        Ok(s) => s,
        Err(r) => return *r,
    };

    let Ok(mut hb) = Heartbeat::decode(body) else { return reject(StatusCode::BAD_REQUEST, "malformed heartbeat") };
    let now = state.clock.now();
    if let Err(e) = state.store.record_heartbeat(server.id, now, &hb.agent_version).await {
        tracing::error!(error = %e, "heartbeat write failed");
    }

    if server.status != AgentStatus::Online {
        state.publish(NodeChange::new(server.id, AgentStatus::Online));
    }

    forge_nodes::facts::note_address(server.id, peer_addr.0.ip());

    // The control-plane keys this agent pins: its acknowledgement of the
    // next key (D-167). Never fails the heartbeat.
    if let Err(e) = state.agent_keys.record_ack(&server.id.to_string(), &hb.pinned_server_keys, now).await {
        tracing::warn!(server = %server.id, error = %e, "recording the agent's pinned keys failed");
    }

    // OS, kernel and CPU facts: collected on connect, daily and right after
    // the agent changes version (facts.rs).
    state.facts_collector().maybe_collect(server.id, server.agent_version != hb.agent_version);

    // Compose containers that changed since the last push: stored rows and
    // names follow them between deploys (D-172).
    if let Some(st) = &hb.stack_states {
        let (state, id, json) = (state.clone(), server.id, st.states_json.clone());
        tokio::spawn(async move {
            let ports = forge_stacks::stack_states::StatePorts {
                stacks: &state.store,
                tenancy: &state.store,
                clock: state.clock.as_ref(),
            };

            if forge_stacks::stack_states::ingest(ports, id, &json).await {
                state.nodes.names.poke();
            }
        });
    }

    // Native service containers that changed since the last push: the
    // reconciler records their state and drift (D-177).
    if let Some(st) = &hb.app_states {
        let (reconciler, id, json, names) = (state.reconciler.clone(), server.id, st.states_json.clone(), st.names);
        tokio::spawn(async move { reconciler.observe_node(id, &json, names).await });
    }

    // Containers that ended by themselves, for the console's live events (D-324).
    if !hb.container_exits.is_empty() {
        let (feed, id, exits) = (state.activity.clone(), server.id, crate::live_events::exits(&hb.container_exits));
        tokio::spawn(async move { feed.container_exits(id, exits, now).await });
    }

    // Commands of terminals Forge opened (D-325).
    if !hb.session_commands.is_empty() {
        let commands = crate::command_log::reported(std::mem::take(&mut hb.session_commands));
        let (log, id) = (state.remote.command_log.clone(), server.id);
        tokio::spawn(async move { log.received(id, commands).await });
    }

    // Adopted systemd units: their state, and checks for new ones (D-298).
    if let Some(units) = &hb.unit_states {
        let (ingest, id, units) = (state.health_area.ingest.clone(), server.id, units.clone());
        tokio::spawn(async move { ingest.observe_units(id, &units).await });
    }

    // The fleet's names (D-084): on change, on reconnect and every few minutes.
    state.nodes.names.on_heartbeat(server.id, server.status != AgentStatus::Online);

    if let Some(m) = &hb.metrics {
        state.telemetry.record(server.id, forge_telemetry::metrics::Sample::from_wire(now, m));
        state.telemetry.set_volumes(server.id, forge_telemetry::metrics::volumes_from_wire(m));
        state.telemetry.set_traffic(server.id, now.0, m.traffic.clone());

        // CPU, memory and root disk as observations for alert rules (#11, D-085
        // amendment). In the background: a heartbeat stays cheap, and a
        // recorder error never fails it.
        if forge_health::measures::due(server.id, now) {
            let fresh_ms = (u64::from(state.config.heartbeat_hold_secs) * 3_000).clamp(1_000, 3_600_000);
            let obs = forge_health::measures::from_metrics(server.id, m, now, fresh_ms);
            let (health, id) = (state.health.clone(), server.id);
            tokio::spawn(async move {
                if let Err(e) = health.record_from_agent(id, obs).await {
                    tracing::warn!(server = %id, error = %e, "recording node measurements failed");
                }
            });
        }
    }

    // Agents with a spool upload node history and container data to the
    // analytics worker themselves (D-142). Older agents still send them
    // here; they are forwarded to the worker as received.
    let container_logs_ack = if hb.spool.is_some() { 0 } else { forward_telemetry(&state, server.id, now, &hb).await };

    // Health check results of the apps on this node (D-085).
    state.health_area.ingest.ingest(server.id, hb.health);

    for p in &hb.progress {
        state.hub.append_progress(server.id, &p.operation_id, &p.text);
    }

    for r in hb.results {
        let op = r.operation_id.clone();

        if !state.hub.resolve(server.id, r) {
            tracing::debug!(server = %server.id, operation = %op, "result for an operation not sent to this node dropped");
        }
    }

    // An agent that restarted after taking commands will never answer them.
    let lost = state.hub.agent_uptime(server.id, Duration::from_secs(hb.uptime_secs));
    if !lost.is_empty() {
        tracing::warn!(server = %server.id, operations = ?lost, "the agent restarted after taking these commands; their jobs retry");
    }

    // Long-poll: hold until a command arrives or the hold time elapses.
    let mut commands = state.hub.take(server.id, MAX_COMMANDS_PER_RESPONSE);
    if commands.is_empty() {
        let notify = state.hub.notifier(server.id);
        let hold = super::hold::idle_hold(Duration::from_secs(u64::from(state.config.heartbeat_hold_secs)));

        // Someone is watching this node's live charts: answer sooner.
        let hold =
            if state.telemetry.is_watched(server.id) { hold.min(forge_telemetry::metrics::LIVE_HOLD) } else { hold };

        // A command is streaming output: come back within a second.
        let hold = if hb.streaming { hold.min(Duration::from_secs(1)) } else { hold };
        let _ = tokio::time::timeout(hold, notify.notified()).await;
        commands = state.hub.take(server.id, MAX_COMMANDS_PER_RESPONSE);
    }

    let renew = peer.0.as_ref().is_some_and(|p| forge_pki::renewal_due(p.not_before, p.not_after, now));
    let container_telemetry = container_telemetry_config(&state, server.id).await;

    proto(&HeartbeatResponse {
        commands,
        next_interval_secs: 0,
        renew_certificate: renew,
        container_telemetry,
        container_logs_ack,
        analytics: analytics_config(&state, server.id),
        server_keys: Some(state.agent_keys.announcement(&server.id.to_string(), state.clock.now())),
    })
}

/// What the node collects: its node settings plus the services whose
/// logs it collects. `None` until the service list is first built, so the
/// node keeps what it collects now rather than stop or widen collection.
/// With analytics off the config turns collection off, and the list stays
/// empty.
async fn container_telemetry_config(state: &AppState, server: ServerId) -> Option<ContainerTelemetryConfig> {
    let log = if state.analytics_enabled { state.analytics_maps.log_apps_for(server)? } else { Default::default() };
    let mut cfg = state.container_telemetry.config_for(server).await;
    cfg.per_service = true;
    cfg.apps = log.apps.clone();
    cfg.adopted = log.adopted.clone();

    Some(cfg)
}

/// What the node needs for its spool and log listener (D-142); `None`
/// while analytics is off.
fn analytics_config(state: &AppState, server: ServerId) -> Option<forge_proto::messages::AnalyticsAgentConfig> {
    if !state.analytics_enabled {
        return None;
    }

    Some(forge_proto::messages::AnalyticsAgentConfig {
        url: state.config.worker_agent_url(),
        spool: Some(state.config.analytics.spool.wire()),
        keys: state.analytics_maps.keys_for(server).as_ref().clone(),
        listener: Some(state.config.analytics.listener.wire()),
        port: analytics_port(state),
    })
}

/// The worker's upload port for agents that dial it on their own server
/// URL's host (D-167); 0 when analytics is off or the URL is configured.
pub(super) fn analytics_port(state: &AppState) -> u32 {
    if !state.analytics_enabled {
        return 0;
    }

    state.config.worker_agent_port().map_or(0, u32::from)
}

/// Forwards a heartbeat's metrics and container lines to the analytics
/// worker (D-141), re-encoded as the node sent them; forge-server keeps
/// none of it. Returns the container batch `seq` to acknowledge: the
/// batch's once stored, else 0 so the node sends it again. Never fails the
/// heartbeat; the worker answers within its own deadline.
async fn forward_telemetry(state: &AppState, server: ServerId, now: forge_core::Timestamp, hb: &Heartbeat) -> u64 {
    if !state.analytics_enabled {
        return 0;
    }

    let metrics = hb.metrics.as_ref().map(Message::encode_to_vec).unwrap_or_default();
    let logs = hb.container_logs.as_ref().map(Message::encode_to_vec).unwrap_or_default();
    if metrics.is_empty() && logs.is_empty() {
        return 0;
    }

    let t = forge_core::analytics::NodeTelemetry { server, now, metrics: &metrics, container_logs: &logs };
    match state.telemetry_sink.forward_telemetry(t).await {
        Ok(ack) => ack,
        Err(e) => {
            tracing::debug!(server = %server, error = %e, "heartbeat telemetry not stored; the node sends it again");
            0
        }
    }
}
