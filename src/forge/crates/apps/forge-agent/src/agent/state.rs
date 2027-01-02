//! The agent's state and how it is loaded or built.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use anyhow::Context;
use forge_core::{Backoff, Clock, SystemClock};
use forge_proto::CommandVerifier;
use forge_proto::messages::CommandResult;
use tokio::sync::mpsc;

use crate::config::{AgentConfig, AgentIdentity, StatePaths};
use crate::executor::{CommandExecutor, LocalExecutor};
use crate::link::{Endpoint, Link};
use crate::policy::LocalPolicy;
use crate::{service, tls};

/// Least time between two compose state pushes.
pub(super) const STACK_PUSH_GAP: Duration = Duration::from_secs(10);
/// Least time between two looks at the containers' states, unless a command
/// may have changed them.
pub(super) const CONTAINER_CHECK_GAP: Duration = Duration::from_secs(10);
/// Long-poll requests can be held by the server; allow for that.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(90);
pub(super) const RECONNECT: Backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));
pub(super) const MAX_RESULTS: usize = 64;
/// How long a file operation may take and still report on the next
/// heartbeat; slower ones report later from the background.
pub(super) const QUICK_WAIT: Duration = Duration::from_secs(2);
/// Longest wait for the helper's container lines before a heartbeat.
pub(super) const CONTAINER_POLL: Duration = Duration::from_secs(3);

/// A running agent.
#[derive(Debug)]
pub struct Agent {
    pub(super) paths: StatePaths,
    pub(super) identity: AgentIdentity,
    pub(super) link: Link,
    pub(super) verifier: CommandVerifier,
    pub(super) policy: LocalPolicy,
    pub(super) executor: Arc<dyn CommandExecutor>,
    pub(super) clock: SystemClock,
    pub(super) pending_results: Vec<CommandResult>,
    /// Results of long-running commands finished in the background.
    pub(super) background: (mpsc::UnboundedSender<CommandResult>, mpsc::UnboundedReceiver<CommandResult>),
    /// Background operations still running, by operation id (for cancel).
    pub(super) running: Arc<std::sync::Mutex<std::collections::HashMap<String, tokio::task::AbortHandle>>>,
    pub(super) started: Instant,
    pub(super) sampler: crate::telemetry::metrics::Sampler,
    /// Default health checks of the apps deployed here.
    pub(super) health: crate::health::Runner,
    /// Container shells this agent holds open (D-114).
    pub(super) exec_shells: crate::container_exec::ShellCount,
    /// Container log and metric collection, as the server last said;
    /// `None` until the first answer that carries it, so a restarted agent
    /// does not widen collection to every service before it hears back.
    pub(super) containers: Option<forge_proto::messages::ContainerTelemetryConfig>,
    /// The container log batch the spool holds, for the helper.
    pub(super) container_ack: u64,
    /// Compose container rows last pushed (hash) and when: names follow
    /// replicas between deploys (D-172).
    pub(super) stack_push: (u64, Option<Instant>),
    /// Native service container rows last pushed (hash) and when (D-177).
    pub(super) app_push: (u64, Option<Instant>),
    /// When the containers' states were last asked for, since the start.
    pub(super) containers_checked: Option<Duration>,
    /// A command that may have changed containers ran since then.
    pub(super) recheck_containers: AtomicBool,
    /// Time of the newest container exit Forge has, epoch ms.
    pub(super) exits_after: i64,
    /// The recorder run and the last terminal command Forge received.
    pub(super) commands_after: (String, u64),
    /// Systemd units last pushed (D-298).
    pub(super) unit_push: crate::health::units::LastPush,
    /// The packages Forge installed here, as it last named them (D-352).
    pub(super) watched_packages: Vec<forge_proto::package_states::WatchedPackage>,
    /// Their states last pushed.
    pub(super) package_push: crate::health::units::LastPush,
    /// Spool, local log listener and uploader (D-142); `None` when the
    /// spool folder cannot be opened (the agent then runs without it).
    pub(super) analytics: Option<crate::telemetry::node_analytics::NodeAnalytics>,
    /// The control-plane keys this agent pins (D-167); empty for an agent
    /// enrolled before, which checks the CA and host name until Forge
    /// announces its keys over that link.
    pub(super) pins: crate::pins::PinSet,
    /// The pin file exists but is unreadable: every connection is refused
    /// until it is fixed (fail closed).
    pub(super) pins_broken: bool,
}

impl Agent {
    /// A self-update is waiting for this agent to confirm it (issue #4).
    pub(super) fn paths_marker_exists(&self) -> bool {
        crate::updates::self_update::marker(&self.paths.dir).exists()
    }

    /// Loads an enrolled agent from its state directory.
    pub fn load(paths: StatePaths) -> anyhow::Result<Self> {
        let config: AgentConfig = paths.load_config().context("reading agent.toml")?;
        let identity = paths.load_identity().context("reading identity.json (is the agent enrolled?)")?;
        let dir = paths.dir.clone();
        let executor = LocalExecutor::new(service::platform()).reporting(config.command_lists());
        let agent = Self::from_parts(paths, config, identity, Box::new(executor))?;

        // Default health checks of the apps deployed here (D-085). The loop
        // starts on the first heartbeat, inside the async runtime.
        crate::health::init(&dir);

        Ok(agent)
    }

    /// Builds an agent with an injected executor (used by tests and fleet-sim).
    pub fn from_parts(
        paths: StatePaths,
        config: AgentConfig,
        identity: AgentIdentity,
        executor: Box<dyn CommandExecutor>,
    ) -> anyhow::Result<Self> {
        let endpoint = Endpoint::parse(&config.server_url)?;

        // Fail closed: only a missing file means "not pinned yet", and not
        // while an enrollment's pins still wait for the root helper.
        crate::pins::check_adopted(&paths.dir).map_err(|m| {
            tracing::error!("{m}");
            anyhow::anyhow!(m)
        })?;
        let pins = crate::pins::load(&paths.pins()).map_err(|e| {
            let m = crate::pins::unreadable_message(&e, &paths.pins());
            tracing::error!(error = %e, "{m}");
            anyhow::anyhow!(m)
        })?;
        let tls = tls::for_agent(
            &pins.fingerprints(),
            &endpoint.authority(),
            &std::fs::read_to_string(paths.ca())?,
            &std::fs::read_to_string(paths.cert())?,
            &std::fs::read_to_string(paths.key())?,
        )?;
        let analytics_url = config.analytics_url.clone();

        let analytics = match identity.server_id.parse::<uuid::Uuid>() {
            Ok(node) => match crate::telemetry::node_analytics::NodeAnalytics::open(
                &paths.dir.join("spool"),
                node,
                analytics_url,
                tls.clone(),
            ) {
                Ok(a) => Some(a),
                Err(e) => {
                    tracing::error!(error = %e, "the analytics spool cannot be opened; node data is not collected");
                    None
                }
            },
            Err(_) => None,
        };

        let link = Link::new(endpoint, tls, REQUEST_TIMEOUT);
        let public_key =
            forge_secrets::crypto::b64url_decode(&identity.command_public_key).context("bad command key")?;
        let clock = SystemClock;
        let verifier = CommandVerifier::new(public_key, identity.server_id.clone(), clock.now());

        Ok(Self {
            policy: LocalPolicy::new(&config.allowed_commands),
            paths,
            identity,
            link,
            verifier,
            executor: Arc::from(executor),
            clock,
            background: mpsc::unbounded_channel(),
            running: Arc::default(),
            pending_results: Vec::new(),
            started: Instant::now(),
            sampler: if config.top_processes {
                crate::telemetry::metrics::Sampler::new()
            } else {
                crate::telemetry::metrics::Sampler::without_top_processes()
            },
            health: crate::health::Runner::default(),
            exec_shells: crate::container_exec::ShellCount::default(),
            containers: None,
            container_ack: 0,
            stack_push: (0, None),
            app_push: (0, None),
            containers_checked: None,
            recheck_containers: AtomicBool::new(false),
            exits_after: crate::telemetry::node_analytics::now_ms(),
            commands_after: (String::new(), 0),
            unit_push: None,
            watched_packages: Vec::new(),
            package_push: None,
            analytics,
            pins,
            pins_broken: false,
        })
    }

    #[must_use]
    pub fn server_id(&self) -> &str {
        &self.identity.server_id
    }
}
