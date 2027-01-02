//! Composition root: the only place concrete adapters are chosen and wired
//! into services. Everything else depends on ports.

use std::sync::Arc;
use std::time::Duration;

use anyhow::Context;
use forge_audit::{AuditLog, AuditSigner, CheckpointFiles};
use forge_authz::{CedarAuthorizer, PolicyEngine};
use forge_core::ports::{AuditRepository, Authorizer, RoleBindingRepository};
use forge_core::{Backoff, Clock, SystemClock};
use forge_identity::oidc::{OidcConfig, OidcProvider, OpenIdConnectProvider};
use forge_identity::{IdentityConfig, IdentityService};
use forge_jobs::{EngineConfig, JobEngine, JobRegistry};
use forge_pki::CertificateAuthority;
use forge_plugin_host::{ForgeHostFunctions, PluginHost, PluginHostConfig, ProcessRunner};
use forge_proto::CommandSigner;
use forge_sdk::signing::TrustStore;
use forge_secrets::{Envelope, LocalKeyProvider};
use forge_store::Store;
use tokio::sync::broadcast;

use crate::agent_hub::CommandQueue;
use crate::config::ServerConfig;
use forge_nodes::agent_dist::AgentDist;
use forge_nodes::jobs::agent_command::AgentCommandJob;
use forge_nodes::jobs::diagnostics::DiagnosticsJob;
use forge_nodes::jobs::node_bootstrap::NodeBootstrapJob;

pub use crate::app_state::AppState;

/// All services, constructed once at start-up.
#[derive(Debug)]
pub struct Services {
    /// Handles every area shares; `Services` dereferences to it.
    pub platform: Arc<crate::platform::Platform>,
    pub policy: Arc<PolicyEngine>,
    pub authz: Arc<dyn Authorizer>,
    pub audit: Arc<AuditLog>,
    pub identity: IdentityService,
    /// The sign-in area's state (S4): throttles, challenges, factors, OIDC.
    pub sign_in: crate::api::areas::SignInState,
    /// The connectors area's state (S4): OAuth, consent, device sign-in, MCP.
    pub connectors: crate::api::areas::ConnectorsState,
    /// Open terminal and exec sessions (`forge sessions`, issue #5).
    pub remote_sessions: forge_remote::remote_sessions::RemoteSessions,
    /// The access area's state (S4): profiles, assignments, groups.
    pub access: crate::api::areas::AccessState,
    /// Nodes' Docker Engine API over mutual TLS (D-125).
    pub docker: Arc<forge_remote::docker_engine::DockerEngines>,
    /// Keeps services in their desired state (D-177).
    pub reconciler: Arc<crate::reconcile::ServiceReconciler>,
    pub ca: Arc<CertificateAuthority>,
    /// The control-plane key agents pin and its rotation (D-167).
    pub agent_keys: Arc<forge_nodes::agent_keys::AgentKeys>,
    /// Live events of the console and their history (D-324).
    pub activity: Arc<forge_activity::ActivityFeed>,
    pub envelope: Envelope,
    pub ssh: Arc<dyn forge_core::remote::RemoteConnector>,
    /// Signs short-lived user certificates for browser terminal sessions.
    pub ssh_ca: Arc<forge_ssh::SshUserCa>,
    /// Live node metrics and connectivity results (in memory).
    pub telemetry: Arc<forge_telemetry::metrics::Telemetry>,
    /// Reads from the analytics database, through the analytics worker
    /// (D-127, D-141).
    pub analytics: Arc<dyn forge_core::analytics::AnalyticsReader>,
    /// Forwards service logs and heartbeat telemetry to the analytics worker.
    pub telemetry_sink: Arc<dyn forge_core::analytics::TelemetrySink>,
    /// `[analytics] engine` is not `off`: a worker runs.
    pub analytics_enabled: bool,
    /// The analytics worker's control-socket client.
    pub analytics_client: Arc<forge_telemetry::analytics_worker::WorkerClient>,
    /// Runs and restarts the analytics worker.
    pub analytics_worker: Arc<forge_telemetry::analytics_worker::WorkerSupervisor>,
    /// Keeps the worker's node, service and key maps current.
    pub analytics_maps: Arc<forge_telemetry::analytics_worker::MapsPublisher>,
    /// The remote-access area's state (S4): tunnels, terminals, Docker.
    pub remote: crate::api::areas::RemoteState,
    /// The telemetry area's state (S4): logs, metrics, analytics settings.
    pub telemetry_area: crate::api::areas::TelemetryState,
    /// Logs and metrics of every Docker container on the nodes.
    pub container_telemetry: Arc<forge_telemetry::container_telemetry::ContainerTelemetry>,
    /// Observations: validation, freshness and transitions (D-085).
    pub health: forge_health::ObservationRecorder,
    /// The file explorer's state (S4): files on nodes and SFTP grants.
    pub files_area: crate::api::areas::FilesState,
    /// Docker Swarm in Swarm clusters (D-154).
    pub swarm: Arc<forge_nodes::swarm::SwarmService>,
    /// `[security.access]`, parsed once (D-161).
    pub access_lists: crate::net_access::Lists,
    /// Agent enrollment attempts per client address.
    pub enroll_attempts: crate::rate_limit::Windows<std::net::IpAddr>,
    /// API-wide rate limits per client address (D-161).
    pub limiter: crate::net_access::Limiter,
    /// Container registries and their sealed credentials (D-158).
    pub registries: Arc<crate::registries::RegistryService>,
    /// RustFS containers on nodes, settings after install, IAM (D-170).
    /// Adopts the containers of removed object stores (D-180).
    pub store_upgrade: Arc<crate::store_upgrade::StoreUpgrade>,
    /// The ingress area's state (S4): sites, routing, certificates.
    pub ingress: crate::api::areas::IngressState,
    /// The tenancy area's state (S4): users, workspaces, bindings, projects.
    pub tenancy: crate::api::areas::TenancyState,
    /// The stacks area's state (S4): Compose and Swarm stacks.
    pub stacks: crate::api::areas::StacksState,
    /// The workloads area's state (S4): services, releases, registries,
    /// webhooks and Docker resources.
    pub workloads: crate::api::areas::WorkloadsState,
    /// The nodes area's state (S4): servers, facts, names, agents, fabric.
    pub nodes: crate::api::areas::NodesState,
    /// The health and alerting area's state (S4): alerts, notifications,
    /// silences, observations, service health checks.
    pub health_area: crate::api::areas::HealthState,
    /// The administration area's state (S4): settings, plugins, the vault,
    /// jobs, audit and the other modules that stay in `forge-server`.
    pub admin: crate::api::areas::AdminState,
}

impl std::ops::Deref for Services {
    type Target = crate::platform::Platform;

    /// The shared handles, so `state.store` and helpers that take
    /// `&Platform` work on the whole server state too.
    fn deref(&self) -> &crate::platform::Platform {
        &self.platform
    }
}

impl Services {
    pub async fn build(config: ServerConfig) -> anyhow::Result<AppState> {
        let access_lists = config.access_lists();
        let data = config.data_dir.clone();
        std::fs::create_dir_all(data.join("keys")).with_context(|| format!("creating {}", data.display()))?;

        // Only the service user may read or write the database, its WAL, the
        // keys, the CA, backups and staged updates (also mitigates
        // RUSTSEC-2026-0459, see DECISIONS.md D-032). The data directory
        // itself must work; anything else that can't be changed is reported.
        let unfixed = crate::perms::harden(&data).map_err(anyhow::Error::msg)?;

        for (path, err) in &unfixed {
            tracing::warn!(
                path = %path.display(),
                error = %err,
                "could not make this file owner-only; fix it with `chown forge:forge <path> && chmod go-rwx <path>`"
            );
        }

        let clock: Arc<dyn Clock> = Arc::new(SystemClock);

        let store = Store::connect(&config.database_url()).await.context("opening database")?;

        // Sites from before D-203 claim their domains; earlier conflicts
        // are reported and left for an administrator to resolve.
        for t in forge_core::ports::SiteRepository::claim_all_site_domains(&store).await? {
            tracing::warn!(
                domain = %t.domain,
                site = %t.site_id,
                "two sites of a workspace serve this domain; change one of them (this one keeps it)"
            );
        }

        // Analytics settings: forge.toml plus the administrators' overrides (D-136).
        if config.analytics.removed_memory_limit_mb.is_some() {
            tracing::warn!(
                "[analytics] memory_limit_mb is no longer used and is ignored; embedded_memory_mb caps the engine's memory"
            );
        }

        let tuning_defaults = config.analytics.tuning();
        let tuning_overrides = forge_telemetry::analytics_tuning::load(&store).await?;
        let (tuning_tx, tuning_rx) = tokio::sync::watch::channel(tuning_defaults.with(&tuning_overrides));
        let worker_config = analytics_worker_config(&config, *tuning_rx.borrow()).context("analytics settings")?;
        let analytics_enabled = worker_config.is_some();
        let analytics_client = Arc::new(forge_telemetry::analytics_worker::WorkerClient::new(
            analytics_enabled,
            tuning_rx.clone(),
            clock.clone(),
        ));
        let envelope = Envelope::new(Arc::new(LocalKeyProvider::load_or_create(&data.join("keys/master.key"))?));
        let logs = Arc::new(forge_telemetry::logs::Logs::new(forge_telemetry::logs::LogsDeps {
            keys: Arc::new(store.clone()),
            apps: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            sink: analytics_client.clone(),
            clock: clock.clone(),
            envelope: envelope.clone(),
        }));
        let log_signals =
            Arc::new(forge_telemetry::log_signals::LogSignalService::new(forge_telemetry::log_signals::SignalDeps {
                signals: Arc::new(store.clone()),
                clock: clock.clone(),
            }));
        let pins = Arc::new(crate::pins::PinService::new(crate::pins::PinDeps {
            pins: Arc::new(store.clone()),
            projects: Arc::new(store.clone()),
            services: Arc::new(store.clone()),
            tenancy: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            clusters: Arc::new(store.clone()),
            clock: clock.clone(),
        }));
        let container_telemetry = Arc::new(forge_telemetry::container_telemetry::ContainerTelemetry::new(
            forge_telemetry::container_telemetry::TelemetryDeps {
                settings: Arc::new(store.clone()),
                clock: clock.clone(),
                analytics_enabled,
            },
        ));
        let hub = Arc::new(CommandQueue::new());
        let woken = hub.clone();
        let analytics_maps = Arc::new(forge_telemetry::analytics_worker::MapsPublisher::new(
            forge_telemetry::analytics_worker::MapsDeps {
                servers: Arc::new(store.clone()),
                services: Arc::new(store.clone()),
                keys: Arc::new(store.clone()),
                wake_node: Box::new(move |node| woken.notifier(node).notify_one()),
            },
        ));

        // Tunnel sockets live in memory: rows still open are from before this
        // start and are closed as such (D-100).
        match forge_core::tunnels::TunnelRepository::close_open_tunnels(&store, clock.now(), "server_restart").await {
            Ok(0) => {}
            Ok(n) => tracing::info!(count = n, "tunnels open at the last stop are recorded as closed"),
            Err(e) => tracing::warn!(error = %e, "could not close stale tunnel rows"),
        }

        let public_address =
            crate::public_address::load(&store, config.public_url.as_deref().unwrap_or_default()).await?;
        let allowed_hosts = crate::allowed_hosts::load(&store).await?;
        let mfa_methods =
            forge_identity::mfa_methods::MfaMethods::load(Arc::new(store.clone()), Arc::new(store.clone())).await?;
        let mfa_policy = forge_identity::mfa_policy::MfaPolicy::load(
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            config.configured_mfa_required(),
        )
        .await?;

        // Authorization: load every persisted role binding as a template link.
        let policy = Arc::new(PolicyEngine::with_clock(clock.clone())?);

        for b in store.list_bindings().await? {
            policy.link_binding(&b)?;
        }

        // Access profiles (D-086): built-ins equal to their roles, then every
        // active profile's latest revision and every unexpired assignment.
        forge_identity::access::load(&store, policy.as_ref(), clock.now()).await?;
        forge_identity::accounts::load_liveness(&store, &store, policy.as_ref()).await?;
        let authz: Arc<dyn Authorizer> = Arc::new(CedarAuthorizer::new(policy.clone(), Arc::new(store.clone())));

        let checkpoints = CheckpointFiles::new(&data, config.audit.checkpoint_dir.as_deref());
        let key_in_use = store.last_entry().await?.is_some() || checkpoints.any();
        let audit = Arc::new(
            AuditLog::new(
                Arc::new(store.clone()),
                Arc::new(AuditSigner::load(&config.audit_key_path(), key_in_use)?),
                clock.clone(),
            )
            .with_checkpoints(checkpoints),
        );

        let ca = Arc::new(CertificateAuthority::load_or_create(&data.join("pki"), clock.now())?);
        let signer = Arc::new(CommandSigner::load_or_create(&data.join("keys/command.key"))?);

        // The control-plane key agents pin (D-167): made by `init` or on the
        // first start after an upgrade.
        let (agent_keys, keys_created) = forge_nodes::agent_keys::AgentKeys::load_or_create(
            forge_nodes::agent_keys::AgentKeysDeps {
                settings: Arc::new(store.clone()),
                envelope: envelope.clone(),
                ca: ca.clone(),
                signer: signer.clone(),
                hostnames: config.agent_hostnames.clone(),
                policy: config.agent_tls,
                online_window: Duration::from_secs(u64::from(config.offline_after_secs.max(30))),
            },
            clock.now(),
        )
        .await?;
        let agent_keys = Arc::new(agent_keys);

        if keys_created {
            let ev = forge_core::model::AuditEvent::new(
                "system:forge",
                forge_nodes::agent_keys::AUDIT_KEY_CREATE,
                forge_core::EntityRef::platform(),
                forge_core::model::AuditOutcome::Success,
            )
            .with_details(serde_json::json!({ "keys": agent_keys.keys() }));
            audit.append(ev).await?;
        }

        let mut worker_config = worker_config;
        if let Some(w) = &mut worker_config {
            attach_agent_listener(w, &config, &ca, &agent_keys);
        }

        let analytics_worker = Arc::new(forge_telemetry::analytics_worker::WorkerSupervisor::new(
            forge_telemetry::analytics_worker::SupervisorDeps {
                config: worker_config,
                client: analytics_client.clone(),
                maps: analytics_maps.clone(),
                audit: audit.clone(),
                clock: clock.clone(),
                tuning: tuning_rx,
            },
        ));
        let analytics_control = Arc::new(forge_telemetry::analytics_control::AnalyticsControl::new(
            forge_telemetry::analytics_control::ControlDeps {
                engine: if analytics_enabled {
                    config.analytics.engine
                } else {
                    forge_telemetry::analytics_engine::AnalyticsEngine::Off
                },
                defaults: tuning_defaults,
                overrides: tuning_overrides,
                tx: tuning_tx,
                settings: Arc::new(store.clone()),
                clock: clock.clone(),
                worker: analytics_client.clone(),
                supervisor: analytics_worker.clone(),
            },
        ));

        let identity_config = IdentityConfig {
            oidc_auto_provision: config.oidc.as_ref().is_some_and(|o| o.auto_provision),
            refresh_token_ttl: Duration::from_secs(u64::from(config.security.refresh_token_days) * 24 * 3600),
            ..IdentityConfig::default()
        };
        let identity = IdentityService::new(
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            envelope.clone(),
            clock.clone(),
            identity_config,
        )
        .with_connectors(Arc::new(store.clone()), config.mcp.enabled)
        .with_client_metadata(
            Arc::new(
                crate::client_metadata::HttpClientMetadata::new(config.mcp.metadata_allow_local)
                    .context("creating the client metadata HTTP client")?,
            ),
            config.mcp.metadata_allow_local,
        )
        .with_password_resets(Arc::new(store.clone()));
        let session_activity =
            Arc::new(forge_identity::session_activity::SessionActivityLog::new(Arc::new(store.clone()), clock.clone()));
        let passkeys = forge_identity::passkeys::PasskeyService::new(
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            clock.clone(),
        );

        let oidc = match &config.oidc {
            Some(o) => {
                // The redirect URL must be stable: OIDC needs a pinned address.
                let pinned = public_address.pinned().ok_or_else(|| {
                    anyhow::anyhow!(
                        "[oidc] needs a pinned console address: set public_url in forge.toml or run `forge-server public-address set <url>`"
                    )
                })?;
                Some(Self::oidc_provider(&pinned, o).await?)
            }
            None => None,
        };

        let ssh_ca = Arc::new(forge_ssh::SshUserCa::load_or_create(&data.join("keys/ssh_user_ca"))?);

        let dist = Arc::new(AgentDist::scan(&config.agent_dist_dir(), crate::VERSION));
        let mut registry = JobRegistry::new();
        registry.register(Arc::new(AgentCommandJob {
            hub: hub.clone(),
            signer: signer.clone(),
            servers: Arc::new(store.clone()),
            certificates: Arc::new(store.clone()),
            envelope: envelope.clone(),
            clock: clock.clone(),
            sites: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
            authz: authz.clone(),
            ttl: Duration::from_secs(120),
        }));
        registry.register(Arc::new(DiagnosticsJob));
        let rollout_engine = Arc::new(std::sync::OnceLock::new());
        registry.register(Arc::new(forge_nodes::jobs::agent_rollout::AgentRolloutJob {
            engine: rollout_engine.clone(),
            jobs: Arc::new(store.clone()),
            poll: Duration::from_millis(config.jobs.poll_ms.max(200) * 4),
            dist: dist.clone(),
            clock: clock.clone(),
            servers: Arc::new(store.clone()),
            batch_deadline: config.update.agent_batch_timeout(),
        }));
        registry.register(Arc::new(forge_nodes::jobs::agent_update::AgentUpdateJob {
            hub: hub.clone(),
            signer: signer.clone(),
            servers: Arc::new(store.clone()),
            dist: dist.clone(),
            clock: clock.clone(),
            download: forge_nodes::jobs::agent_update::DownloadBase {
                node_public_url: config.node_public_url.clone(),
                address: public_address.clone(),
            },
            come_back: Duration::from_secs(6 * 60),
            jobs: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
        }));
        let registries = Arc::new(crate::registries::RegistryService {
            repo: Arc::new(store.clone()),
            envelope: envelope.clone(),
            clock: clock.clone(),
            login: Arc::new(crate::registry_login::HttpRegistryLogin::new()),
            in_use: crate::registries::ImagesInUse {
                services: Arc::new(store.clone()),
                stacks: Arc::new(store.clone()),
            },
            test_cooldown: forge_identity::once_per_window::OncePerWindow::new(crate::registries::TEST_COOLDOWN),
        });
        let rollout_effects: Arc<std::sync::OnceLock<Arc<dyn crate::deploy::RolloutEffects>>> =
            Arc::new(std::sync::OnceLock::new());
        let node_rpc =
            forge_nodes::node_rpc::NodeRpc { hub: hub.clone(), signer: signer.clone(), clock: clock.clone() };
        let node_fit = forge_nodes::node_fit::NodeFit {
            rpc: node_rpc.clone(),
            servers: Arc::new(store.clone()),
            fabrics: Arc::new(store.clone()),
        };
        let app_job = Arc::new(crate::jobs::AppJob {
            hub: hub.clone(),
            signer: signer.clone(),
            servers: Arc::new(store.clone()),
            apps: Arc::new(store.clone()),
            settings: Arc::new(store.clone()),
            installations: Arc::new(store.clone()),
            files: Arc::new(store.clone()),
            vault: Arc::new(store.clone()),
            audit: audit.clone(),
            envelope: envelope.clone(),
            clock: clock.clone(),
            deploys: Arc::new(store.clone()),
            releases: Arc::new(store.clone()),
            fabrics: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
            registries: registries.clone(),
            logs: logs.clone(),
            fit: node_fit.clone(),
            effects: rollout_effects.clone(),
        });
        registry.register(app_job.clone());
        let endpoints = Arc::new(forge_ingress::endpoints::EndpointService { files: Arc::new(store.clone()) });
        let docker_resources = Arc::new(crate::docker_resources::DockerResources {
            rpc: node_rpc.clone(),
            servers: Arc::new(store.clone()),
            services: Arc::new(store.clone()),
        });
        let service_adopt = Arc::new(crate::service_adopt::AdoptService {
            rpc: node_rpc.clone(),
            services: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            tenancy: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
            envelope: envelope.clone(),
            clock: clock.clone(),
        });
        let store_upgrade = Arc::new(crate::store_upgrade::StoreUpgrade {
            pending: Arc::new(store.clone()),
            adopt: service_adopt.clone(),
            services: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            tenancy: Arc::new(store.clone()),
            vault: Arc::new(store.clone()),
            audit: audit.clone(),
        });
        let webhooks = Arc::new(crate::webhooks::WebhookService {
            repo: Arc::new(store.clone()),
            jobs: Arc::new(store.clone()),
            services: Arc::new(store.clone()),
            envelope: envelope.clone(),
            clock: clock.clone(),
            limits: crate::webhooks::Limits::default(),
            per_hook: crate::webhooks::Windows::default(),
            per_ip: crate::webhooks::Windows::default(),
        });
        let webhook_run_as = Arc::new(forge_identity::webhook_run_as::WebhookRunAs {
            accounts: Arc::new(store.clone()),
            users: Arc::new(store.clone()),
            policy: policy.clone(),
            liveness: policy.clone(),
            clock: clock.clone(),
        });
        let swarm = Arc::new(forge_nodes::swarm::SwarmService {
            swarms: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            clusters: Arc::new(store.clone()),
            tenancy: Arc::new(store.clone()),
            files: Arc::new(store.clone()),
            deploys: Arc::new(store.clone()),
            services: Arc::new(store.clone()),
            rpc: node_rpc.clone(),
            envelope: envelope.clone(),
            clock: clock.clone(),
            node_cache: std::sync::Mutex::default(),
        });
        let node_ops = forge_nodes::jobs::node_op::NodeOps {
            hub: hub.clone(),
            signer: signer.clone(),
            servers: Arc::new(store.clone()),
            clock: clock.clone(),
        };
        let deploy = Arc::new(crate::deploy::DeployService {
            job_records: Arc::new(store.clone()),
            files: Arc::new(store.clone()),
            apps: Arc::new(store.clone()),
            tenancy: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            tags: Arc::new(store.clone()),
            sites: Arc::new(store.clone()),
            releases: Arc::new(store.clone()),
            deploys: Arc::new(store.clone()),
            settings: Arc::new(store.clone()),
            swarm: swarm.clone(),
            clock: clock.clone(),
        });
        registry.register(Arc::new(crate::jobs::deploy::DeployJob {
            apps: Arc::new(store.clone()),
            releases: Arc::new(store.clone()),
            deploys: Arc::new(store.clone()),
            runner: app_job,
            service: deploy.clone(),
            effects: rollout_effects.clone(),
            engine: rollout_engine.clone(),
            audit: audit.clone(),
            clock: clock.clone(),
            tick: Duration::from_millis(config.jobs.poll_ms.clamp(200, 3_000) * 5),
            swarm: swarm.clone(),
            swarms: Arc::new(store.clone()),
            ops: node_ops.clone(),
            registries: registries.clone(),
        }));
        let docker = Arc::new(forge_remote::docker_engine::DockerEngines::new(
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            envelope.clone(),
            clock.clone(),
        ));
        registry.register(Arc::new(crate::jobs::swarm_service::SwarmServiceJob {
            ops: node_ops.clone(),
            swarm: swarm.clone(),
            swarms: Arc::new(store.clone()),
            services: Arc::new(store.clone()),
            deploys: Arc::new(store.clone()),
            envelope: envelope.clone(),
            registries: registries.clone(),
        }));
        let swarm_stacks = Arc::new(forge_stacks::swarm_stacks::SwarmStacks {
            swarm: swarm.clone(),
            stacks: Arc::new(store.clone()),
            tenancy: Arc::new(store.clone()),
            swarms: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            clusters: Arc::new(store.clone()),
            services: Arc::new(store.clone()),
            files: Arc::new(store.clone()),
            fabrics: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
            envelope: envelope.clone(),
            stats_cache: std::sync::Mutex::default(),
        });
        registry.register(Arc::new(crate::jobs::docker_op::DockerOpJob {
            ops: node_ops.clone(),
            registries: registries.clone(),
        }));
        registry.register(Arc::new(forge_nodes::jobs::swarm::SwarmMemberJob {
            ops: node_ops.clone(),
            swarms: Arc::new(store.clone()),
            envelope: envelope.clone(),
        }));

        for enable in [true, false] {
            let link = forge_nodes::jobs::docker_endpoint::NodeLink { ops: node_ops.clone(), engines: docker.clone() };

            if enable {
                registry.register(Arc::new(forge_nodes::jobs::docker_endpoint::DockerEndpointEnableJob { link }));
            } else {
                registry.register(Arc::new(forge_nodes::jobs::docker_endpoint::DockerEndpointDisableJob { link }));
            }
        }

        let stack_rollout_engine = Arc::new(std::sync::OnceLock::new());

        for handler in forge_stacks::jobs::handlers(forge_stacks::jobs::JobPorts {
            hub: hub.clone(),
            signer: signer.clone(),
            ops: node_ops.clone(),
            servers: Arc::new(store.clone()),
            clusters: Arc::new(store.clone()),
            fabrics: Arc::new(store.clone()),
            files: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
            forge_dns: config.dns.second_tier(),
            tenancy: Arc::new(store.clone()),
            stacks: Arc::new(store.clone()),
            services: Arc::new(store.clone()),
            job_records: Arc::new(store.clone()),
            swarms: Arc::new(store.clone()),
            swarm_stacks: swarm_stacks.clone(),
            envelope: envelope.clone(),
            clock: clock.clone(),
            registries: registries.clone(),
            engine: stack_rollout_engine.clone(),
            rollout_poll: Duration::from_secs(1),
        }) {
            registry.register(handler);
        }

        registry.register(Arc::new(forge_nodes::jobs::package::PackageJob {
            hub: hub.clone(),
            signer: signer.clone(),
            servers: Arc::new(store.clone()),
            installations: Arc::new(store.clone()),
            versions: Arc::new(store.clone()),
            clock: clock.clone(),
        }));
        registry.register(Arc::new(forge_nodes::jobs::package_versions::PackageVersionsJob {
            hub: hub.clone(),
            signer: signer.clone(),
            versions: Arc::new(store.clone()),
            clock: clock.clone(),
        }));
        let ssh: Arc<dyn forge_core::remote::RemoteConnector> = Arc::new(forge_ssh::SshConnector::default());
        registry.register(Arc::new(NodeBootstrapJob {
            connector: ssh.clone(),
            secrets: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            enrollment: Arc::new(store.clone()),
            clusters: Arc::new(store.clone()),
            ssh_endpoints: Arc::new(store.clone()),
            logins: Arc::new(store.clone()),
            audit: audit.clone(),
            envelope: envelope.clone(),
            dist: dist.clone(),
            ca_fingerprint: ca.fingerprint().to_owned(),
            agent_keys: agent_keys.clone(),
            ssh_user_ca: ssh_ca.public_openssh(),
            node_forge_url: config.node_forge_url().to_owned(),
            node_agent_url: config.node_agent_url().to_owned(),
            clock: clock.clone(),
            online_timeout: Duration::from_secs(120),
            console: crate::api::onboarding::push_job,
        }));
        let jobs = Arc::new(JobEngine::new(
            Arc::new(store.clone()),
            authz.clone(),
            audit.clone(),
            registry,
            clock.clone(),
            EngineConfig {
                lease: Duration::from_secs(config.jobs.lease_secs),
                concurrency: config.jobs.concurrency,
                poll_interval: Duration::from_millis(config.jobs.poll_ms),
                retry: Backoff::new(Duration::from_secs(1), Duration::from_secs(300)),
                ..EngineConfig::default()
            },
        ));
        let _ = rollout_engine.set(jobs.clone());
        let reconciler = Arc::new(crate::reconcile::ServiceReconciler::new(crate::reconcile::ReconcilerPorts {
            services: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            deploys: Arc::new(store.clone()),
            job_repo: Arc::new(store.clone()),
            users: Arc::new(store.clone()),
            settings: Arc::new(store.clone()),
            mfa_policy: mfa_policy.clone(),
            files: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
            environments: Arc::new(store.clone()),
            audit: audit.clone(),
            clock: clock.clone(),
            jobs: jobs.clone(),
        }));
        let _ = stack_rollout_engine.set(jobs.clone());
        let telemetry = Arc::new(forge_telemetry::metrics::Telemetry::default());
        let service_files = Arc::new(crate::service_files::ServiceFiles {
            services: Arc::new(store.clone()),
            servers: Arc::new(store.clone()),
            tenancy: Arc::new(store.clone()),
            tags: Arc::new(store.clone()),
            facts: Arc::new(store.clone()),
            files: Arc::new(store.clone()),
            telemetry: telemetry.clone(),
            swarm: swarm.clone(),
            envelope: envelope.clone(),
            clock: clock.clone(),
            jobs: jobs.clone(),
            deploy: deploy.clone(),
        });

        let mut trust = TrustStore::new();

        for p in &config.trusted_publishers {
            trust.trust(&p.publisher, &p.public_key).with_context(|| format!("trusted publisher {}", p.publisher))?;
        }

        let plugins = Arc::new(PluginHost::new(
            Arc::new(store.clone()),
            authz.clone(),
            audit.clone(),
            Arc::new(ProcessRunner::new(config.plugin_runner_path())),
            ForgeHostFunctions::new(Arc::new(store.clone()), authz.clone()),
            trust,
            clock.clone(),
            PluginHostConfig {
                artifacts_dir: data.join("plugins"),
                api_version: forge_sdk::PLUGIN_API_VERSION.into(),
                fault_threshold: 3,
            },
        ));

        let sftp_host_key = if config.sftp.enabled {
            Some(Arc::new(
                forge_file_gateway::HostKey::load_or_create(&data.join("keys/sftp_host_ed25519"))
                    .map_err(anyhow::Error::msg)?,
            ))
        } else {
            None
        };

        let files = forge_files::FileService::new(
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            authz.clone(),
            audit.clone(),
            Arc::new(forge_remote::file_transport::HubFileTransport {
                signer: signer.clone(),
                hub: hub.clone(),
                clock: clock.clone(),
            }),
            clock.clone(),
        );
        let files = Arc::new(if config.sftp.enabled {
            files
                .with_grants(Arc::new(store.clone()), config.sftp.max_hours)
                .with_never_expiry(config.sftp.allow_never_expiry)
        } else {
            files
        });

        let health_secrets =
            Arc::new(forge_health::health_secrets::HealthSecrets::new(forge_health::health_secrets::Ports {
                apps: Arc::new(store.clone()),
                authority: Arc::new(store.clone()),
                vault: Arc::new(store.clone()),
                users: Arc::new(store.clone()),
                bindings: Arc::new(store.clone()),
                authz: authz.clone(),
                audit: audit.clone(),
                envelope: envelope.clone(),
                clock: clock.clone(),
            }));
        let health = forge_health::ObservationRecorder::new(
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            clock.clone(),
            forge_health::RecorderConfig::default(),
        );
        let timezone = forge_identity::timezone::Timezone::load(Arc::new(store.clone())).await?;
        let branding = forge_identity::branding::Branding::load(Arc::new(store.clone())).await?;
        let notifier = forge_alerts::notify::Notifier {
            brand: Arc::new(branding.clone()),
            times: Arc::new(timezone.clone()),
            store: Arc::new(store.clone()),
            alerts: Arc::new(store.clone()),
            transport: Arc::new(
                forge_alerts::notifying::HttpTransport::new(config.alerts.target_rules())
                    .context("creating the notification HTTP client")?,
            ),
            mail: Arc::new(forge_alerts::notify_mail::SmtpMailer::new(
                config.alerts.target_rules(),
                &public_address.get(),
            )),
            secrets: Arc::new(forge_alerts::notifying::VaultSecrets {
                vault: Arc::new(store.clone()),
                envelope: envelope.clone(),
            }),
            names: Arc::new(forge_alerts::notifying::StoreNames {
                servers: Arc::new(store.clone()),
                apps: Arc::new(store.clone()),
                packages: Arc::new(store.clone()),
                certificates: crate::alert_evidence::certificates(&store),
            }),
            sources: forge_alerts::notify::background::Sources {
                servers: Arc::new(store.clone()),
                services: Arc::new(store.clone()),
                environments: Arc::new(store.clone()),
                projects: Arc::new(store.clone()),
                clusters: Arc::new(store.clone()),
                volumes: telemetry.clone(),
            },
            clock: clock.clone(),
            config: config.alerts.notify_config(public_address.clone(), forge_alerts::notifying::LEASE),
            pauses: forge_alerts::notify::ChannelPauses::default(),
            silences: forge_alerts::silence::Silences {
                store: Arc::new(store.clone()),
                alerts: Arc::new(store.clone()),
                resolver: Arc::new(store.clone()),
                clock: clock.clone(),
            },
            people: forge_alerts::notify::people::People {
                users: Arc::new(store.clone()),
                bindings: Arc::new(store.clone()),
                authorizer: authz.clone(),
                resolver: Arc::new(store.clone()),
            },
        };
        let system_email = forge_identity::system_email::SystemEmail::new(
            Arc::new(store.clone()),
            envelope.clone(),
            Arc::new(notifier.clone()),
            Arc::new(branding.clone()),
        );
        let signed_out = broadcast::channel(64).0;
        let password_recovery = forge_identity::password_recovery::PasswordRecovery::new(
            identity.clone(),
            system_email.clone(),
            audit.clone(),
            public_address.clone(),
            signed_out.clone(),
        );
        let agent_updates = Arc::new(forge_nodes::agent_update_overview::AgentUpdateOverview::new(
            Arc::new(store.clone()),
            Arc::new(store.clone()),
            dist.clone(),
        ));
        let remote_sessions = forge_remote::remote_sessions::RemoteSessions::default();
        let platform = Arc::new(crate::platform::Platform {
            config,
            store,
            clock,
            jobs,
            hub,
            signer,
            public_address,
            allowed_hosts,
        });
        let activity = crate::live_events::feed(&platform);
        let command_log = crate::command_log::log(&platform, node_rpc.clone(), envelope.clone(), audit.clone());
        let sign_in = crate::api::areas::SignInState::new(crate::api::areas::SignInHandles {
            config: platform.config.clone(),
            clock: platform.clock.clone(),
            users: Arc::new(platform.store.clone()),
            api_keys: Arc::new(platform.store.clone()),
            bindings: Arc::new(platform.store.clone()),
            accounts: Arc::new(platform.store.clone()),
            settings: Arc::new(platform.store.clone()),
            admin_address: crate::public_address::AdminAddressSources::from_platform(&platform),
            audit: audit.clone(),
            authz: authz.clone(),
            identity: identity.clone(),
            passkeys,
            oidc,
            password_recovery,
            remote_sessions: remote_sessions.clone(),
            mfa_policy,
            mfa_methods,
        });
        let access = crate::api::areas::AccessState::new(crate::api::areas::AccessHandles {
            platform: platform.clone(),
            policy: policy.clone(),
            authz: authz.clone(),
        });
        let telemetry_area = crate::api::areas::TelemetryState::new(crate::api::areas::TelemetryArea {
            clock: platform.clock.clone(),
            hub: platform.hub.clone(),
            node_jobs: platform.node_job_runner(),
            telemetry: telemetry.clone(),
            analytics: analytics_client.clone(),
            logs,
            log_signals,
            analytics_maps: analytics_maps.clone(),
            container_telemetry: container_telemetry.clone(),
            analytics_control,
            analytics_queries: Arc::new(forge_telemetry::analytics_queries::AnalyticsQueries {
                sql: analytics_client.clone(),
                saved: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
            }),
            nodes: Arc::new(forge_telemetry::telemetry_nodes::TelemetryNodes::new(
                Arc::new(platform.store.clone()),
                Arc::new(platform.store.clone()),
                platform.config.node_agent_url(),
            )),
            fleet_containers: forge_nodes::fleet_containers::FleetContainers::new(node_rpc.clone()),
            fleet_metrics: forge_telemetry::fleet::FleetMetrics { analytics: analytics_client.clone() },
            environments: forge_nodes::environments::Environments {
                tenancy: Arc::new(platform.store.clone()),
                projects: Arc::new(platform.store.clone()),
                services: Arc::new(platform.store.clone()),
            },
        });
        let health_area = crate::api::areas::HealthState::new(crate::api::areas::HealthArea {
            clock: platform.clock.clone(),
            services: Arc::new(platform.store.clone()),
            checks: Arc::new(forge_health::health_checks::HealthChecks {
                services: Arc::new(platform.store.clone()),
                observations: Arc::new(platform.store.clone()),
                servers: Arc::new(platform.store.clone()),
                fabrics: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
            }),
            vault_use: crate::api::vault::VaultUse {
                bindings: Arc::new(platform.store.clone()),
                vault: Arc::new(platform.store.clone()),
            },
            notifier: notifier.clone(),
            rules: Arc::new(forge_alerts::rules::AlertRules {
                alerts: Arc::new(platform.store.clone()),
                tenancy: Arc::new(platform.store.clone()),
                servers: Arc::new(platform.store.clone()),
                installations: Arc::new(platform.store.clone()),
                certificates: crate::alert_evidence::certificates(&platform.store),
                observations: Arc::new(platform.store.clone()),
                resolver: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
                max_per_workspace: platform.config.alerts.max_rules_per_workspace as usize,
            }),
            coverage: forge_alerts::coverage::RuleCoverage {
                source: Arc::new(crate::alert_evidence::source(&platform)),
                servers: Arc::new(platform.store.clone()),
                services: Arc::new(platform.store.clone()),
                installations: Arc::new(platform.store.clone()),
                certificates: crate::alert_evidence::certificates(&platform.store),
                clock: platform.clock.clone(),
            },
            alarms: Arc::new(forge_alerts::alarms::Alarms {
                alerts: Arc::new(platform.store.clone()),
                state: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
            }),
            stats: Arc::new(forge_alerts::stats::AlertStats {
                counts: Arc::new(platform.store.clone()),
                alerts: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
            }),
            observations: Arc::new(platform.store.clone()),
            ingest: Arc::new(forge_health::health_ingest::HealthIngest::new(forge_health::health_ingest::Ports {
                services: Arc::new(platform.store.clone()),
                deployments: Arc::new(platform.store.clone()),
                servers: Arc::new(platform.store.clone()),
                facts: Arc::new(platform.store.clone()),
                fabrics: Arc::new(platform.store.clone()),
                live_address: forge_nodes::facts::live_address,
                commands: platform.hub.clone(),
                signer: platform.signer.clone(),
                clock: platform.clock.clone(),
                recorder: health.clone(),
            })),
            health_secrets: health_secrets.clone(),
        });
        let downloads = Arc::new(tokio::sync::Semaphore::new(16));
        let image_registry: Arc<dyn forge_core::package_versions::ImageTagSource> =
            Arc::new(forge_registry::Registry::new().context("no HTTP client for container registries")?);
        let package_versions = Arc::new(forge_nodes::package_versions::VersionCatalog {
            versions: Arc::new(platform.store.clone()),
            registry: image_registry.clone(),
            servers: Arc::new(platform.store.clone()),
            installations: Arc::new(platform.store.clone()),
            facts: Arc::new(platform.store.clone()),
            jobs: platform.jobs.clone(),
            clock: platform.clock.clone(),
        });
        let packages = Arc::new(forge_nodes::packages::Packages {
            versions: package_versions.clone(),
            servers: Arc::new(platform.store.clone()),
            installations: Arc::new(platform.store.clone()),
            facts: Arc::new(platform.store.clone()),
            jobs: platform.jobs.clone(),
            clock: platform.clock.clone(),
        });
        let node_jobs: Arc<dyn forge_core::node_jobs::NodeJobs> = Arc::new(platform.node_job_runner());
        let fabric_reconciler =
            Arc::new(forge_nodes::fabric::FabricReconciler::new(forge_nodes::fabric::ReconcilerPorts {
                fabrics: Arc::new(platform.store.clone()),
                servers: Arc::new(platform.store.clone()),
                clusters: Arc::new(platform.store.clone()),
                tenancy: Arc::new(platform.store.clone()),
                services: Arc::new(platform.store.clone()),
                facts: Arc::new(platform.store.clone()),
                addresses: platform.node_addresses(),
                jobs: node_jobs.clone(),
                error_message: |e| crate::api::node_job_error(e).message,
                clock: platform.clock.clone(),
            }));
        let fabric = Arc::new(forge_nodes::fabric::Fabrics {
            fabrics: Arc::new(platform.store.clone()),
            servers: Arc::new(platform.store.clone()),
            clusters: Arc::new(platform.store.clone()),
            tenancy: Arc::new(platform.store.clone()),
            services: Arc::new(platform.store.clone()),
            settings: Arc::new(platform.store.clone()),
            addresses: platform.node_addresses(),
            suffix: forge_nodes::names::NameSuffix {
                settings: Arc::new(platform.store.clone()),
                configured: platform.config.names.suffix.clone(),
            },
            jobs: node_jobs,
            clock: platform.clock.clone(),
        });
        let names = Arc::new(forge_nodes::names::Names::new(
            forge_nodes::names::NamesPorts {
                servers: Arc::new(platform.store.clone()),
                services: Arc::new(platform.store.clone()),
                deploys: Arc::new(platform.store.clone()),
                facts: Arc::new(platform.store.clone()),
                stacks: Arc::new(platform.store.clone()),
                clusters: Arc::new(platform.store.clone()),
                tenancy: Arc::new(platform.store.clone()),
                fabrics: Arc::new(platform.store.clone()),
                compose: Arc::new(crate::names::StackCompose),
                hub: platform.hub.clone(),
                signer: platform.signer.clone(),
                clock: platform.clock.clone(),
                live_address: forge_nodes::facts::live_address,
            },
            forge_nodes::names::NamesConfig {
                enabled: platform.config.names.enabled,
                containers: platform.config.names.containers,
                upstream_forge_dns: platform.config.dns.second_tier().iter().map(ToString::to_string).collect(),
                records_path: (!platform.config.dns.listen.is_empty()).then(|| platform.config.dns.records_path()),
            },
            forge_nodes::names::NameSuffix {
                settings: Arc::new(platform.store.clone()),
                configured: platform.config.names.suffix.clone(),
            },
        ));
        let deploy_log = forge_deploy_log::DeployLog::new(Arc::new(platform.store.clone()), platform.clock.clone());
        let reach = Arc::new(forge_identity::console_access::WorkspaceReach {
            bindings: Arc::new(platform.store.clone()),
            permissions: Arc::new(platform.store.clone()),
            resolver: Arc::new(platform.store.clone()),
            clock: platform.clock.clone(),
        });
        let nodes = crate::api::areas::NodesState::new(crate::api::areas::NodesArea {
            platform: platform.clone(),
            servers: Arc::new(platform.store.clone()),
            logins: Arc::new(platform.store.clone()),
            facts: Arc::new(platform.store.clone()),
            clusters: Arc::new(platform.store.clone()),
            cluster_profiles: Arc::new(platform.store.clone()),
            fabrics: Arc::new(platform.store.clone()),
            tenancy: Arc::new(platform.store.clone()),
            installations: Arc::new(platform.store.clone()),
            settings: Arc::new(platform.store.clone()),
            secrets: Arc::new(platform.store.clone()),
            enrollment: Arc::new(platform.store.clone()),
            users: Arc::new(platform.store.clone()),
            tags: Arc::new(platform.store.clone()),
            services: Arc::new(platform.store.clone()),
            stacks: Arc::new(platform.store.clone()),
            job_records: Arc::new(platform.store.clone()),
            swarm_members: Arc::new(platform.store.clone()),
            reach: reach.clone(),
            cluster_service: Arc::new(forge_nodes::clusters::Clusters {
                clusters: Arc::new(platform.store.clone()),
                cluster_profiles: Arc::new(platform.store.clone()),
                fabrics: Arc::new(platform.store.clone()),
                tenancy: Arc::new(platform.store.clone()),
                swarm_members: Arc::new(platform.store.clone()),
                services: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
            }),
            enrolment: Arc::new(forge_nodes::enrolment::Enrolment {
                tenancy: Arc::new(platform.store.clone()),
                clusters: Arc::new(platform.store.clone()),
                enrollment: Arc::new(platform.store.clone()),
                ca: ca.clone(),
                agent_keys: agent_keys.clone(),
                clock: platform.clock.clone(),
            }),
            revocation: Arc::new(forge_nodes::revocation::Revocation {
                servers: Arc::new(platform.store.clone()),
                enrollment: Arc::new(platform.store.clone()),
                accounts: Arc::new(platform.store.clone()),
                identity: identity.clone(),
                throttle: sign_in.login_throttle.clone(),
                mfa_policy: sign_in.mfa_policy.clone(),
                mfa_methods: sign_in.mfa_methods.clone(),
                clock: platform.clock.clone(),
            }),
            hostnames: Arc::new(forge_nodes::hostname::Hostnames {
                servers: Arc::new(platform.store.clone()),
                facts: Arc::new(platform.store.clone()),
            }),
            onboarding: Arc::new(forge_nodes::onboarding::Onboarding {
                tenancy: Arc::new(platform.store.clone()),
                clusters: Arc::new(platform.store.clone()),
                secrets: Arc::new(platform.store.clone()),
                envelope: envelope.clone(),
                ssh: ssh.clone(),
                jobs: platform.jobs.clone(),
                clock: platform.clock.clone(),
            }),
            packages: packages.clone(),
            package_states: forge_nodes::package_states::PackageStateReports {
                installations: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
            },
            package_versions: package_versions.clone(),
            image_versions: Arc::new(forge_nodes::package_versions::images::ImageVersions {
                versions: Arc::new(platform.store.clone()),
                registry: image_registry.clone(),
                logins: registries.clone(),
                clock: platform.clock.clone(),
            }),
            package_updates: Arc::new(forge_nodes::package_updates::PackageUpdates {
                installations: Arc::new(platform.store.clone()),
                settings: Arc::new(platform.store.clone()),
                users: Arc::new(platform.store.clone()),
                job_records: Arc::new(platform.store.clone()),
                packages: packages.clone(),
                versions: Arc::new(platform.store.clone()),
                audit: audit.clone(),
                clock: platform.clock.clone(),
                error_message: |e| crate::error::ApiError::from(e).message,
            }),
            commands: Arc::new(forge_nodes::commands::NodeCommands {
                servers: Arc::new(platform.store.clone()),
                jobs: platform.jobs.clone(),
            }),
            fabric,
            fabric_reconciler,
            names,
            audit: audit.clone(),
            authz: authz.clone(),
            identity: identity.clone(),
            envelope: envelope.clone(),
            ca: ca.clone(),
            agent_keys: agent_keys.clone(),
            dist: dist.clone(),
            downloads,
            agent_updates: Arc::new(forge_nodes::agent_updates::AgentUpdates {
                overview: agent_updates,
                servers: Arc::new(platform.store.clone()),
                environments: Arc::new(platform.store.clone()),
                settings: Arc::new(platform.store.clone()),
                users: Arc::new(platform.store.clone()),
                job_records: Arc::new(platform.store.clone()),
                authz: authz.clone(),
                jobs: platform.jobs.clone(),
                audit: audit.clone(),
                clock: platform.clock.clone(),
                concurrency: platform.config.jobs.concurrency,
                error_message: |e| crate::error::ApiError::from(e).message,
            }),
            ssh: ssh.clone(),
            ssh_ca: ssh_ca.clone(),
            telemetry: telemetry.clone(),
            swarm: swarm.clone(),
            activity: activity.clone(),
            analytics_maps: analytics_maps.clone(),
            reconciler: reconciler.clone(),
            deploy_log: deploy_log.clone(),
            sign_in: sign_in.clone(),
        });
        let ingress_profiles = Arc::new(forge_ingress::profiles::Profiles {
            servers: Arc::new(platform.store.clone()),
            clusters: Arc::new(platform.store.clone()),
            profiles: Arc::new(platform.store.clone()),
            sites: Arc::new(platform.store.clone()),
            node_jobs: Arc::new(platform.node_job_runner()),
            addresses: platform.node_addresses(),
            audit: audit.clone(),
            clock: platform.clock.clone(),
            error_message: |e| crate::error::ApiError::from(e).message,
        });
        let ingress_routing = Arc::new(forge_ingress::routing::Routing {
            fabrics: Arc::new(platform.store.clone()),
            servers: Arc::new(platform.store.clone()),
            addresses: platform.node_addresses(),
            deployments: Arc::new(platform.store.clone()),
            services: Arc::new(platform.store.clone()),
            tenancy: Arc::new(platform.store.clone()),
            clusters: Arc::new(platform.store.clone()),
            swarms: Arc::new(platform.store.clone()),
            sites: Arc::new(platform.store.clone()),
            profiles: Arc::new(platform.store.clone()),
            traffic: Arc::new(platform.store.clone()),
        });
        let sites = Arc::new(forge_ingress::sites::Sites {
            sites: Arc::new(platform.store.clone()),
            servers: Arc::new(platform.store.clone()),
            services: Arc::new(platform.store.clone()),
            clusters: Arc::new(platform.store.clone()),
            routing: ingress_routing.clone(),
            profiles: ingress_profiles.clone(),
            endpoints: endpoints.clone(),
            node_jobs: Arc::new(platform.node_job_runner()),
            audit: audit.clone(),
            clock: platform.clock.clone(),
        });
        let unhealthy = Arc::new(forge_ingress::unhealthy::UnhealthyCopies {
            traffic: Arc::new(platform.store.clone()),
            health: Arc::new(forge_health::copy_health::CopyHealthService {
                observations: Arc::new(platform.store.clone()),
                services: Arc::new(platform.store.clone()),
                clock: platform.clock.clone(),
            }),
            services: Arc::new(platform.store.clone()),
            deployments: Arc::new(platform.store.clone()),
            sites: sites.clone(),
            audit: audit.clone(),
            clock: platform.clock.clone(),
            changed: std::sync::Mutex::default(),
        });
        let ingress = crate::api::areas::IngressState::new(crate::api::areas::IngressArea {
            clock: platform.clock.clone(),
            audit: audit.clone(),
            envelope: envelope.clone(),
            endpoints,
            certificates: Arc::new(forge_ingress::tls_certificates::Certificates::new(
                Arc::new(platform.store.clone()),
                Arc::new(platform.store.clone()),
                platform.clock.clone(),
                envelope.clone(),
            )),
            reach,
            telemetry: telemetry.clone(),
            profiles: ingress_profiles,
            routing: ingress_routing,
            sites,
        });
        let stacks = crate::api::areas::StacksState::new(crate::api::areas::StacksArea {
            clock: platform.clock.clone(),
            jobs: platform.jobs.clone(),
            stacks: Arc::new(platform.store.clone()),
            tenancy: Arc::new(platform.store.clone()),
            servers: Arc::new(platform.store.clone()),
            clusters: Arc::new(platform.store.clone()),
            fabrics: Arc::new(platform.store.clone()),
            files: Arc::new(platform.store.clone()),
            facts: Arc::new(platform.store.clone()),
            job_records: Arc::new(platform.store.clone()),
            services: Arc::new(platform.store.clone()),
            settings: Arc::new(platform.store.clone()),
            forge_dns: platform.config.dns.second_tier(),
            vault: crate::api::vault::VaultUse {
                bindings: Arc::new(platform.store.clone()),
                vault: Arc::new(platform.store.clone()),
            },
            envelope: envelope.clone(),
            swarm_stacks,
            swarm: swarm.clone(),
            registries: registries.clone(),
            ingress: ingress.clone(),
            deploy_log: deploy_log.clone(),
        });
        let stack_plans: Arc<dyn forge_core::stacks::StackPlans> = Arc::new(forge_stacks::stack_plans::StackPlanner {
            stacks: Arc::new(platform.store.clone()),
            tenancy: Arc::new(platform.store.clone()),
            servers: Arc::new(platform.store.clone()),
            clusters: Arc::new(platform.store.clone()),
            fabrics: Arc::new(platform.store.clone()),
            files: Arc::new(platform.store.clone()),
            facts: Arc::new(platform.store.clone()),
            forge_dns: platform.config.dns.second_tier(),
            envelope: envelope.clone(),
            jobs: platform.jobs.clone(),
        });
        let environments = forge_nodes::environments::Environments {
            tenancy: Arc::new(platform.store.clone()),
            projects: Arc::new(platform.store.clone()),
            services: Arc::new(platform.store.clone()),
        };
        let workloads = crate::api::areas::WorkloadsState::new(crate::api::areas::WorkloadsArea {
            platform: platform.clone(),
            audit: audit.clone(),
            envelope: envelope.clone(),
            deploy: deploy.clone(),
            deploy_feed: Arc::new(platform.store.clone()),
            deploy_log: deploy_log.clone(),
            environments: environments.clone(),
            service_files,
            service_adopt,
            unhealthy,
            node_fit,
            docker_resources,
            container_reads: forge_nodes::container_reads::ContainerReads { rpc: node_rpc.clone() },
            webhooks,
            webhook_run_as,
            registries: registries.clone(),
            stack_plans: stack_plans.clone(),
            tag_watch: crate::tag_watch::TagWatchPorts {
                clock: platform.clock.clone(),
                settings: Arc::new(platform.store.clone()),
                services: Arc::new(platform.store.clone()),
                stacks: Arc::new(platform.store.clone()),
                job_records: Arc::new(platform.store.clone()),
                deploy: deploy.clone(),
                files: Arc::new(platform.store.clone()),
                audit: audit.clone(),
                mfa_policy: sign_in.mfa_policy.clone(),
                approval_max_age: platform.config.security.approval_max_age(),
                jobs: platform.jobs.clone(),
                registries: registries.clone(),
                swarm: swarm.clone(),
                stack_plans: stack_plans.clone(),
                deploy_log: deploy_log.clone(),
            },
            swarm: swarm.clone(),
            analytics_maps: analytics_maps.clone(),
            nodes: nodes.clone(),
            stacks: stacks.clone(),
            health: health_area.clone(),
        });
        let files_area = crate::api::areas::FilesState::new(crate::api::areas::FilesArea {
            platform: platform.clone(),
            files,
            sftp_host_key,
            sftp_bound: std::sync::OnceLock::new(),
        });
        let agents = forge_agents::AgentPolicy::new(forge_agents::AgentPolicyPorts {
            stacks: Arc::new(platform.store.clone()),
            services: Arc::new(platform.store.clone()),
            tenancy: Arc::new(platform.store.clone()),
            projects: Arc::new(platform.store.clone()),
            servers: Arc::new(platform.store.clone()),
            releases: Arc::new(platform.store.clone()),
            deployments: Arc::new(platform.store.clone()),
            approvals: Arc::new(platform.store.clone()),
            clock: platform.clock.clone(),
        });
        let connectors = crate::api::areas::ConnectorsState::new(crate::api::areas::ConnectorsArea {
            platform: platform.clone(),
            audit: audit.clone(),
            identity: identity.clone(),
            consents: crate::api::connectors::ConsentRequests::default(),
            device_requests: crate::api::device::DeviceRequests::default(),
            mcp_limits: crate::api::mcp::McpLimits::default(),
            metadata_fetches: crate::api::mcp::McpLimits::for_metadata_fetches(),
            agents: agents.clone(),
            sign_in: sign_in.clone(),
        });
        let tenancy = crate::api::areas::TenancyState::new(crate::api::areas::TenancyArea {
            platform: platform.clone(),
            identity: identity.clone(),
            policy: policy.clone(),
            signed_out: signed_out.clone(),
            remote_sessions: remote_sessions.clone(),
            session_activity,
            accounts: forge_identity::accounts::UserAccounts {
                users: Arc::new(platform.store.clone()),
                bindings: Arc::new(platform.store.clone()),
                api_keys: Arc::new(platform.store.clone()),
                sessions: Arc::new(platform.store.clone()),
                service_accounts: Arc::new(platform.store.clone()),
                liveness: policy.clone(),
                access: policy.clone(),
            },
            environments,
        });
        let datastore = forge_datastore::DataStoreAdmin::new(
            Arc::new(platform.store.clone()),
            platform.clock.clone(),
            crate::tasks::store_retention(&platform.config),
        );
        let admin = crate::api::areas::AdminState::new(crate::api::areas::AdminArea {
            platform: platform.clone(),
            audit: audit.clone(),
            identity: identity.clone(),
            envelope: envelope.clone(),
            activity: activity.clone(),
            plugins,
            pins,
            system_email,
            branding,
            datastore,
            timezone,
            sign_in: sign_in.clone(),
            tenancy: tenancy.clone(),
            remote_sessions: remote_sessions.clone(),
            nodes: nodes.clone(),
            agents,
        });
        let tunnels = forge_remote::tunnels::Tunnels::default();
        let exec_streams = forge_remote::container_exec::ExecStreams::default();
        let remote_nodes =
            Arc::new(forge_remote::remote_nodes::RemoteNodes::new(forge_remote::remote_nodes::RemoteNodePorts {
                servers: Arc::new(platform.store.clone()),
                ssh_endpoints: Arc::new(platform.store.clone()),
                facts: Arc::new(platform.store.clone()),
                reach: Arc::new(crate::api::PlatformReach(platform.clone())),
                clock: platform.clock.clone(),
            }));
        let links = Arc::new(forge_remote::tunnel_links::TunnelLinks::new(forge_remote::tunnel_links::LinkPorts {
            registry: tunnels.clone(),
            nodes: remote_nodes.clone(),
            ssh_ca: ssh_ca.clone(),
            signer: platform.signer.clone(),
            commands: platform.hub.clone(),
            clock: platform.clock.clone(),
        }));
        let remote = crate::api::areas::RemoteState::new(crate::api::areas::Remote {
            clock: platform.clock.clone(),
            tunnel_settings: platform.config.tunnels.clone(),
            origins: crate::request_origin::OriginCheck {
                allowed_hosts: platform.allowed_hosts.clone(),
                public_address: platform.public_address.clone(),
            },
            jobs: platform.jobs.clone(),
            ssh: ssh.clone(),
            sign_ins: Arc::new(crate::auth::PlatformSignIns(platform.clone())),
            nodes: remote_nodes.clone(),
            ssh_ca: ssh_ca.clone(),
            tunnel_service: Arc::new(forge_remote::tunnel_service::TunnelService::new(
                tunnels.clone(),
                forge_remote::tunnel_service::TunnelPorts {
                    rows: Arc::new(platform.store.clone()),
                    grants: Arc::new(platform.store.clone()),
                    users: Arc::new(platform.store.clone()),
                    sessions: Arc::new(platform.store.clone()),
                    api_keys: Arc::new(platform.store.clone()),
                    clock: platform.clock.clone(),
                },
            )),
            targets: Arc::new(forge_remote::tunnel_targets::TunnelTargets::new(
                forge_remote::tunnel_targets::TargetPorts {
                    servers: Arc::new(platform.store.clone()),
                    catalogue: Arc::new(crate::remote_ports::PlatformCatalogue {
                        platform: platform.clone(),
                        plans: stack_plans.clone(),
                    }),
                    names: Arc::new(crate::remote_ports::StoredNodeNames(platform.clone())),
                },
            )),
            links,
            tunnels,
            remote_sessions: remote_sessions.clone(),
            logins: crate::remote_policy::logins(&platform),
            rules: crate::remote_policy::rules(&platform),
            approvals: crate::remote_policy::approvals(&platform),
            directory: crate::remote_policy::directory(&platform),
            authz: authz.clone(),
            command_log,
            docker: docker.clone(),
            container_shells: Arc::new(forge_remote::container_exec::ContainerShells::new(
                platform.clock.clone(),
                platform.signer.clone(),
                platform.hub.clone(),
                std::time::Duration::from_secs(u64::from(platform.config.container_shell_open_secs)),
                exec_streams.clone(),
            )),
            exec_streams,
        });
        let state = AppState::new(Self {
            platform,
            policy,
            authz,
            audit,
            identity,
            sign_in,
            connectors,
            remote_sessions,
            access,
            docker,
            reconciler,
            ca,
            agent_keys,
            activity,
            envelope,
            ssh,
            ssh_ca,
            telemetry,
            analytics: analytics_client.clone(),
            telemetry_sink: analytics_client.clone(),
            analytics_enabled,
            analytics_client,
            analytics_worker,
            analytics_maps,
            telemetry_area,
            remote,
            container_telemetry,
            health,
            files_area,
            swarm,
            store_upgrade,
            registries,
            access_lists,
            limiter: crate::net_access::Limiter::default(),
            enroll_attempts: crate::rate_limit::Windows::default(),
            health_area,
            stacks,
            tenancy,
            workloads,
            ingress,
            nodes,
            admin,
        });

        // The rollout job reaches endpoints and health through the API (#73).
        let _ = rollout_effects.set(crate::api::deployments::effects(&state));

        Ok(state)
    }

    async fn oidc_provider(
        public_address: &str,
        o: &crate::config::OidcSettings,
    ) -> anyhow::Result<Arc<dyn OidcProvider>> {
        let secret = std::env::var(&o.client_secret_env)
            .with_context(|| format!("OIDC client secret env var {} is not set", o.client_secret_env))?;
        let provider = OpenIdConnectProvider::discover(OidcConfig {
            issuer_url: o.issuer_url.clone(),
            client_id: o.client_id.clone(),
            client_secret: secret,
            redirect_url: format!("{public_address}/api/v1/auth/oidc/callback"),
            scopes: vec!["openid".into(), "email".into(), "profile".into()],
        })
        .await?;

        Ok(Arc::new(provider))
    }

    /// Audits something Forge did on its own (no user caller), e.g. an update.
    pub async fn audit_system(&self, action: &str, details: serde_json::Value) {
        self.audit_system_outcome(action, forge_core::model::AuditOutcome::Success, details).await;
    }

    /// [`Services::audit_system`] with an explicit outcome (failures).
    pub async fn audit_system_outcome(
        &self,
        action: &str,
        outcome: forge_core::model::AuditOutcome,
        details: serde_json::Value,
    ) {
        crate::system_audit::record(&self.audit, action, outcome, details).await;
    }

    /// Tells the console that a node changed.
    pub fn publish(&self, change: forge_activity::NodeChange) {
        self.activity.node_changed(change);
    }
}

/// Gives the worker its agent upload listener (D-142): the bind address,
/// the CA, and certificates for the control-plane key agents pin (D-167),
/// issued at each worker start and renewed while it runs (D-145) or when
/// the key switches, handed over over stdin and the control socket.
fn attach_agent_listener(
    w: &mut forge_telemetry::analytics_worker::SupervisorConfig,
    config: &ServerConfig,
    ca: &Arc<CertificateAuthority>,
    keys: &Arc<forge_nodes::agent_keys::AgentKeys>,
) {
    w.config.agent_listener = Some(forge_analytics_proto::config::AgentListener {
        listen: config.analytics.worker_agent_listen,
        ca_pem: ca.cert_pem().to_owned(),
        state_dir: config.data_dir.join("analytics-worker").join("spool-ids"),
        max_uploads: config.analytics.max_uploads(),
    });
    w.listener_certs = Some(Arc::new(forge_nodes::agent_keys::WorkerListenerCerts(keys.clone())));
}

/// Worker memory beyond DuckDB's own limit (its buffer manager does not
/// count the worker's buffers, connections and import work).
const DUCKDB_HEADROOM_MB: u64 = 256;

/// How the analytics worker runs for `config`, or `None` when analytics is
/// off (D-141). Validates the engine settings, so a bad `[analytics]`
/// section stops start-up.
fn analytics_worker_config(
    config: &ServerConfig,
    tuning: forge_telemetry::analytics_tuning::Tuning,
) -> anyhow::Result<Option<forge_telemetry::analytics_worker::SupervisorConfig>> {
    use forge_analytics_proto::config::{Endpoint, StoreSelection, WorkerConfig};

    use forge_telemetry::analytics_engine::AnalyticsEngine;

    if config.analytics.removed_memory_limit_mb.is_some() {
        tracing::warn!(
            "[analytics] memory_limit_mb is no longer used and is ignored; embedded_memory_mb caps the engine's memory"
        );
    }

    let store = match config.analytics.engine {
        AnalyticsEngine::Off => return Ok(None),
        AnalyticsEngine::Postgres => {
            tracing::warn!("the PostgreSQL analytics engine is not available in this build; analytics is off");
            return Ok(None);
        }
        AnalyticsEngine::Clickhouse => {
            let base =
                config.analytics.url.as_deref().context("[analytics] url is required for engine = \"clickhouse\"")?;
            StoreSelection::Clickhouse { url: crate::config::compose_url(base, &config.analytics_name(), None)? }
        }
        AnalyticsEngine::Embedded => {
            if cfg!(windows) {
                anyhow::bail!(
                    "the embedded analytics engine runs on Linux only; use engine = \"clickhouse\" or \"off\""
                );
            }

            StoreSelection::Embedded {
                paths: Box::new(forge_telemetry::analytics_install::paths(
                    &config.data_dir,
                    config.analytics.embedded_binary.clone(),
                )),
                port: config.analytics.embedded_port,
                database: config.analytics_name(),
            }
        }
        AnalyticsEngine::Duckdb => {
            let need = u64::from(config.analytics.duckdb_memory_mb) + DUCKDB_HEADROOM_MB;
            let limit = u64::from(config.analytics.worker_memory_limit_mb);
            if limit > 0 && limit < need {
                anyhow::bail!(
                    "[analytics] worker_memory_limit_mb ({limit}) must be at least duckdb_memory_mb plus {DUCKDB_HEADROOM_MB} MiB ({need}): DuckDB runs inside the worker"
                );
            }

            StoreSelection::Duckdb { dir: config.data_dir.join("analytics").join("duckdb") }
        }
        AnalyticsEngine::Memory => StoreSelection::Memory,
    };

    let dir = config.data_dir.join("analytics-worker");
    let endpoint = if cfg!(unix) { Endpoint::Unix { path: dir.join("control.sock") } } else { Endpoint::Loopback };
    let limit = config.analytics.worker_memory_limit_mb;

    Ok(Some(forge_telemetry::analytics_worker::SupervisorConfig {
        binary: config.analytics_worker_path(),
        dir,
        config: WorkerConfig { store, endpoint, tuning, agent_listener: None },
        listener_certs: None,
        password: config.analytics.password.clone(),
        memory_limit_bytes: (limit > 0).then(|| u64::from(limit) * 1024 * 1024),
    }))
}
