//! Orbyn Forge control plane.
//!
//! [`App::start`] wires everything (see [`state`]) and runs three loops:
//! the HTTP API, the agent hub and the job engine, plus small maintenance
//! tasks. It is used by `main` and by the integration tests.

#![allow(
    clippy::disallowed_methods,
    reason = "debt: reads the system time directly; refactor plan step C5 routes every time read through the Clock port"
)]
#![allow(
    clippy::fn_params_excessive_bools,
    reason = "debt: functions with two or more bool parameters; refactor plan step C5 (R5) replaces them with option structs or enums"
)]

pub mod agent_hub;
pub mod allowed_hosts;
pub mod api;
pub mod app_roots;
pub mod app_state;
pub mod auth;
pub mod bootstrap;
mod client_addr;
mod command_log;
pub mod config;
pub mod container_runtime;
pub mod deploy;
pub mod docker_resources;
pub mod error;
pub mod error_codes;
pub mod jobs;
mod live_events;
pub mod names;
pub mod net_access;
pub mod perms;
pub mod pins;
pub mod platform;
pub mod privileged_approval;
pub mod public_address;
pub mod rate_limit;
pub mod reconcile;
pub mod registries;
pub mod registry_login;
mod remote_policy;
pub mod remote_ports;
pub mod request_origin;
pub mod service_adopt;
pub mod service_console;
pub mod service_convert;
pub mod service_files;
pub mod service_jobs;
pub mod service_ports;
pub mod service_spec;
pub mod stack_tag_watch;
pub mod state;
pub mod store_upgrade;
pub mod swarm_objects;
pub mod system_audit;
pub mod tag_watch;
mod tasks;
pub mod ui_embed;
pub mod update;
pub mod webhooks;

use std::net::SocketAddr;

use tokio::net::TcpListener;
use tokio::sync::watch;
use tokio::task::JoinHandle;

pub use config::ServerConfig;
pub use state::{AppState, Services};

/// Version of this build: `FORGE_BUILD_VERSION` at compile time (local test
/// release feeds, `scripts/setup_testing/`), otherwise the crate version.
pub const VERSION: &str = match option_env!("FORGE_BUILD_VERSION") {
    Some(v) => v,
    None => env!("CARGO_PKG_VERSION"),
};

/// The Rust target triple this binary was built for (from the build
/// script). Release asset names use [`update::target`], which can differ:
/// a local glibc build still updates with the musl release.
pub const BUILD_TARGET: &str = match option_env!("FORGE_BUILD_TARGET") {
    Some(t) => t,
    None => "unknown",
};

/// A running control plane.
#[derive(Debug)]
pub struct App {
    pub state: AppState,
    pub api_addr: SocketAddr,
    pub agent_addr: SocketAddr,
    /// SFTP gateway address, when enabled.
    pub sftp_addr: Option<SocketAddr>,
    shutdown: watch::Sender<bool>,
    tasks: Vec<JoinHandle<()>>,
}

impl App {
    /// Builds services, binds both listeners and starts all loops.
    pub async fn start(config: ServerConfig) -> anyhow::Result<Self> {
        let api_listener = TcpListener::bind(config.api_listen).await?;
        let agent_listener = TcpListener::bind(config.agent_listen).await?;
        let state = Services::build(config).await?;

        // One deployment is one workspace (D-016): requests fail closed
        // (`503 multiple_workspaces`) if the store holds more.
        match forge_core::ports::TenancyRepository::list_workspaces(&state.store).await {
            Ok(w) if w.len() > 1 => tracing::error!(
                count = w.len(),
                "the database holds more than one workspace; Forge supports one (D-016) and refuses workspace requests"
            ),
            _ => {}
        }

        Self::start_with(state, api_listener, agent_listener)
    }

    /// Starts on pre-bound listeners (tests bind port 0).
    pub fn start_with(state: AppState, api: TcpListener, agent: TcpListener) -> anyhow::Result<Self> {
        let api_addr = api.local_addr()?;
        let agent_addr = agent.local_addr()?;
        let (shutdown, rx) = watch::channel(false);
        let mut tasks = Vec::new();

        let router = api::router(state.clone());
        let mut srx = rx.clone();
        tasks.push(tokio::spawn(async move {
            tracing::info!(addr = %api_addr, "API listening");

            // The peer address reaches handlers (per-address sign-in limits).
            let app = router.into_make_service_with_connect_info::<std::net::SocketAddr>();
            let serve = axum::serve(api, app).with_graceful_shutdown(async move {
                let _ = srx.changed().await;
            });

            if let Err(e) = serve.await {
                tracing::error!(error = %e, "API server failed");
            }
        }));

        let (hub_state, hub_rx) = (state.clone(), rx.clone());
        tasks.push(tokio::spawn(async move {
            if let Err(e) = agent_hub::serve(hub_state, agent, hub_rx).await {
                tracing::error!(error = %e, "agent hub failed");
            }
        }));

        tasks.push(tokio::spawn(state.activity.clone().run(rx.clone())));
        tasks.push(tokio::spawn(state.jobs.clone().run(rx.clone())));
        tasks.push(tokio::spawn(state.reconciler.clone().run(rx.clone())));
        tasks.push(tokio::spawn(state.store_upgrade.clone().run(rx.clone())));
        tasks.push(tokio::spawn(state.nodes.fabric_reconciler.clone().run(rx.clone())));
        tasks.push(tokio::spawn(state.nodes.names.clone().run(rx.clone())));
        let store = std::sync::Arc::new(state.store.clone());
        let alerts = forge_alerts::alerting::AlertLoop {
            evaluator: forge_alerts::Evaluator {
                alerts: store.clone(),
                state: store.clone(),
                source: std::sync::Arc::new(forge_alerts::alerting::ControlPlaneSource {
                    servers: store.clone(),
                    services: store.clone(),
                    installations: store.clone(),
                    update_notices: store.clone(),
                    certificates: store.clone(),
                    observations: store.clone(),
                    tag_watch: std::sync::Arc::new(tag_watch::TagWatchEvidence { settings: store.clone() }),
                    clock: state.clock.clone(),
                    interval: std::time::Duration::from_millis(state.config.alerts.evaluate_interval_ms),
                }),
                resolver: store,
            },
            terminal: command_log::rules(&state.platform),
            clock: state.clock.clone(),
            interval: std::time::Duration::from_millis(state.config.alerts.evaluate_interval_ms),
        };
        tasks.push(tokio::spawn(forge_alerts::alerting::run(alerts, rx.clone())));
        tasks.push(tokio::spawn(state.remote.command_log.clone().run(state.clock.now(), rx.clone())));
        tasks.push(tokio::spawn(state.remote.approvals.clone().run(rx.clone())));
        let deliver = std::time::Duration::from_millis(state.config.alerts.deliver_interval_ms);
        tasks.push(tokio::spawn(forge_alerts::notifying::run(state.health_area.notifier.clone(), deliver, rx.clone())));
        let sweeper = forge_identity::access::Sweeper {
            store: std::sync::Arc::new(state.store.clone()),
            policy: state.policy.clone(),
            clock: state.clock.clone(),
            audit: state.audit.clone(),
        };
        tasks.push(tokio::spawn(forge_identity::access::run(sweeper, rx.clone())));
        tasks.push(tokio::spawn(tag_watch::run(state.workloads.tag_watch.clone(), rx.clone())));

        let checkpointer = forge_audit::Checkpointer {
            audit: state.audit.clone(),
            admins: std::sync::Arc::new(forge_identity::admin_mail::AdminMail {
                email: state.admin.system_email.clone(),
                bindings: std::sync::Arc::new(state.store.clone()),
                users: std::sync::Arc::new(state.store.clone()),
            }),
        };
        tasks.push(tokio::spawn(checkpointer.run(rx.clone())));

        // The analytics worker (D-141) and the maps it is fed.
        tasks.push(tokio::spawn(state.analytics_worker.clone().run(rx.clone())));
        tasks.push(tokio::spawn(forge_telemetry::analytics_worker::maps::run(
            state.analytics_maps.clone(),
            state.analytics_client.clone(),
            rx.clone(),
        )));
        tasks.push(tokio::spawn(forge_telemetry::logs::run_node_uses(state.telemetry_area.logs.clone(), rx.clone())));
        tasks.push(tokio::spawn(state.ingress.profiles.clone().run_dns_health(rx.clone())));
        tasks.push(tokio::spawn(state.ingress.sites.clone().run_renewals(rx.clone())));
        tasks.push(tokio::spawn(state.workloads.unhealthy.clone().run(rx.clone())));
        let updates = state.nodes.package_updates.clone();
        let stop = rx.clone();
        tasks.push(tokio::spawn(async move { updates.run(stop).await }));
        let versions = state.nodes.package_versions.clone();
        let stop = rx.clone();
        tasks.push(tokio::spawn(async move { versions.run(stop).await }));
        tasks.push(tokio::spawn(api::system_update::run(state.admin.clone(), rx.clone())));
        let agent_updates = state.nodes.agent_updates.clone();
        let stop = rx.clone();
        tasks.push(tokio::spawn(async move { agent_updates.run(stop).await }));

        // Forge-managed SFTP gateway (temporary file access).
        let mut sftp_addr = None;

        if let (true, Some(key)) = (state.config.sftp.enabled, state.files_area.sftp_host_key.clone()) {
            let std_listener = std::net::TcpListener::bind(state.config.sftp.listen)?;
            std_listener.set_nonblocking(true)?;
            let listener = TcpListener::from_std(std_listener)?;
            let addr = listener.local_addr()?;
            sftp_addr = Some(addr);
            let _ = state.files_area.sftp_bound.set(addr);
            tracing::info!(addr = %addr, fingerprint = %key.fingerprint(), "SFTP gateway listening");
            tasks.push(tokio::spawn(forge_file_gateway::serve(
                listener,
                key,
                state.files_area.files.clone(),
                rx.clone(),
            )));
        }

        tasks.push(tokio::spawn(tasks::agent_key_upkeep(state.clone(), rx.clone())));
        tasks.push(tokio::spawn(tasks::offline_monitor(state.clone(), rx)));

        Ok(Self { state, api_addr, agent_addr, sftp_addr, shutdown, tasks })
    }

    /// Signals shutdown and waits for all loops to stop.
    pub async fn stop(self) {
        let _ = self.shutdown.send(true);

        for t in self.tasks {
            let _ = tokio::time::timeout(std::time::Duration::from_secs(5), t).await;
        }
    }
}
