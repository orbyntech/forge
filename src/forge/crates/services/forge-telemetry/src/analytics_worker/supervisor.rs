//! Runs `forge-analytics-worker` as a child of forge-server (D-141).
//!
//! - Spawned with `kill_on_drop`, its stdin held open: the first line is
//!   the control secret, and the worker exits when stdin closes, so it never
//!   outlives forge-server.
//! - It is restarted with back-off when it exits, when its socket stops
//!   answering pings ([`MAX_MISSED_PINGS`] in a row), and when its resident
//!   memory passes `[analytics] worker_memory_limit_mb`. Every restart is
//!   audited (`analytics.worker.restart`) and shown on the Analytics page.
//! - A worker that speaks another protocol version is not restarted in a
//!   loop: it is marked incompatible until forge-server restarts.
//! - A missing binary is not restarted in a loop either: one error names
//!   the path, the status is `binary_missing`, analytics calls answer
//!   [`forge_core::analytics::AnalyticsError::WorkerMissing`], and the
//!   file is looked for again until it appears.
//! - On shutdown stdin is closed and the worker gets [`STOP_WAIT`] to flush
//!   its buffers before it is killed.

use std::path::PathBuf;
use std::process::Stdio;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use forge_analytics_proto::WorkerError;
use forge_analytics_proto::config::{AgentTls, PASSWORD_ENV, READY_PREFIX, WorkerConfig};
use forge_analytics_proto::tuning::Tuning;
use forge_core::model::{AuditEvent, AuditOutcome};
use forge_core::ports::AuditRecorder;
use forge_core::{Backoff, Clock, EntityRef, Timestamp};
use serde::Serialize;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::process::{Child, ChildStdin};
use tokio::sync::watch;

use super::binary;
use super::client::{CallError, WorkerClient};
use super::listener_cert::{ListenerCertState, Renewal};
use super::maps::MapsPublisher;

/// Audit action of a worker restart.
pub const AUDIT_WORKER_RESTART: &str = "analytics.worker.restart";
/// Pings missed in a row before the worker is restarted.
pub const MAX_MISSED_PINGS: u32 = 3;
const CHECK_EVERY: Duration = Duration::from_secs(5);
const PING_WAIT: Duration = Duration::from_secs(5);
/// Longest wait for the worker's `ready` line.
const READY_WAIT: Duration = Duration::from_secs(30);
/// Longest wait for the worker to stop on its own.
const STOP_WAIT: Duration = Duration::from_secs(15);
/// A run this long resets the back-off.
const HEALTHY_RUN: Duration = Duration::from_secs(300);
const BACKOFF: Backoff = Backoff::new(Duration::from_secs(1), Duration::from_secs(60));

/// What the worker is doing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum WorkerStatus {
    /// Analytics is off: no worker runs.
    Off,
    Starting,
    Running,
    /// Stopped; waiting out the back-off before the next start.
    Restarting,
    /// Speaks another protocol version (a stale binary); not restarted.
    Incompatible,
    /// The worker binary is not installed; started once it appears.
    BinaryMissing,
    Stopped,
}

/// Why the worker was restarted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum RestartReason {
    /// It exited on its own (crash or error).
    Exited,
    /// Its socket stopped answering.
    Unresponsive,
    /// Its resident memory passed `worker_memory_limit_mb`.
    MemoryLimit,
    /// It could not be started or did not report ready.
    StartFailed,
}

/// The worker as the console shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct WorkerState {
    pub status: WorkerStatus,
    pub pid: Option<u32>,
    /// Resident memory at the last check, bytes.
    pub rss_bytes: Option<u64>,
    /// `worker_memory_limit_mb` in bytes (`null`: no limit).
    pub memory_limit_bytes: Option<u64>,
    /// Restarts since forge-server started.
    pub restarts: u64,
    /// When the running worker started, epoch ms.
    pub started_at: Option<i64>,
    pub last_restart_at: Option<i64>,
    pub last_restart_reason: Option<RestartReason>,
    /// Why the last start failed, or why it is incompatible.
    pub last_error: Option<String>,
}

/// How to run the worker.
#[derive(Debug, Clone)]
pub struct SupervisorConfig {
    pub binary: PathBuf,
    /// Directory for the configuration file and socket (mode 0700).
    pub dir: PathBuf,
    pub config: WorkerConfig,
    /// The analytics database password, passed in the environment.
    pub password: Option<String>,
    /// Restart above this RSS, bytes (`None`: no limit).
    pub memory_limit_bytes: Option<u64>,
    /// Issues the agent listener's certificate (D-142): a fresh one at each
    /// start, handed over on stdin after the secret, and a new one sent to
    /// the running worker before it expires (D-145).
    pub listener_certs: Option<Arc<dyn ListenerCerts>>,
}

/// A certificate for the worker's agent listener with its validity.
#[derive(Debug, Clone)]
pub struct ListenerCert {
    pub tls: AgentTls,
    pub not_before: Timestamp,
    pub not_after: Timestamp,
}

/// Issues the agent listener's certificates (the Forge CA).
pub trait ListenerCerts: Send + Sync + std::fmt::Debug {
    fn issue(&self, now: Timestamp) -> Result<ListenerCert, forge_pki::PkiError>;
    /// Changes when the key certificates are issued for changes (D-167): a
    /// certificate issued under another generation is renewed at once.
    fn generation(&self) -> u64 {
        0
    }
}

/// Wiring for [`WorkerSupervisor::new`].
#[derive(Debug)]
pub struct SupervisorDeps {
    pub config: Option<SupervisorConfig>,
    pub client: Arc<WorkerClient>,
    pub maps: Arc<MapsPublisher>,
    pub audit: Arc<dyn AuditRecorder>,
    pub clock: Arc<dyn Clock>,
    pub tuning: watch::Receiver<Tuning>,
}

/// The supervisor. `config` is `None` when analytics is off.
#[derive(Debug)]
pub struct WorkerSupervisor {
    d: SupervisorDeps,
    state: Mutex<WorkerState>,
    listener_cert: ListenerCertState,
}

/// How one run of the worker ended.
enum Ended {
    Restart(RestartReason, Option<String>),
    Incompatible(String),
    Shutdown,
}

/// Resident memory of `pid`, bytes (Linux; `None` elsewhere or when gone).
async fn rss(pid: u32) -> Option<u64> {
    let status = tokio::fs::read_to_string(format!("/proc/{pid}/status")).await.ok()?;
    let kb = status.lines().find_map(|l| l.strip_prefix("VmRSS:"))?.split_whitespace().next()?.parse::<u64>().ok()?;

    Some(kb * 1024)
}

impl WorkerSupervisor {
    #[must_use]
    pub fn new(d: SupervisorDeps) -> Self {
        let state = WorkerState {
            status: if d.config.is_some() { WorkerStatus::Starting } else { WorkerStatus::Off },
            pid: None,
            rss_bytes: None,
            memory_limit_bytes: d.config.as_ref().and_then(|c| c.memory_limit_bytes),
            restarts: 0,
            started_at: None,
            last_restart_at: None,
            last_restart_reason: None,
            last_error: None,
        };
        Self { d, state: Mutex::new(state), listener_cert: ListenerCertState::default() }
    }

    fn set<R>(&self, f: impl FnOnce(&mut WorkerState) -> R) -> R {
        f(&mut self.state.lock().unwrap_or_else(PoisonError::into_inner))
    }

    #[must_use]
    pub fn state(&self) -> WorkerState {
        self.set(|s| s.clone())
    }

    /// Writes the configuration file (no secrets) in a 0700 directory.
    async fn write_config(c: &SupervisorConfig) -> std::io::Result<PathBuf> {
        let (dir, path) = (c.dir.clone(), c.dir.join("worker.json"));
        let json = serde_json::to_vec_pretty(&c.config).map_err(std::io::Error::other)?;
        let p = path.clone();
        tokio::task::spawn_blocking(move || -> std::io::Result<()> {
            std::fs::create_dir_all(&dir)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))?;
            }
            forge_secrets::write_private(&p, &json)
        })
        .await
        .map_err(std::io::Error::other)??;

        Ok(path)
    }

    /// Starts the worker; returns it, its stdin and its endpoint.
    async fn start(
        c: &SupervisorConfig,
        secret: &str,
        tls: Option<&AgentTls>,
    ) -> Result<(Child, ChildStdin, String), String> {
        let path = Self::write_config(c).await.map_err(|e| format!("writing the worker configuration: {e}"))?;
        let mut cmd = tokio::process::Command::new(&c.binary);
        cmd.arg("--config")
            .arg(&path)
            .env_remove(PASSWORD_ENV)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .kill_on_drop(true);

        if let Some(pw) = &c.password {
            cmd.env(PASSWORD_ENV, pw);
        }

        let mut child = cmd.spawn().map_err(|e| format!("cannot start {}: {e}", c.binary.display()))?;
        let mut stdin = child.stdin.take().ok_or("the worker has no stdin")?;
        let stdout = child.stdout.take().ok_or("the worker has no stdout")?;
        stdin.write_all(format!("{secret}\n").as_bytes()).await.map_err(|e| format!("handing over the secret: {e}"))?;

        if let Some(tls) = tls {
            let mut line = serde_json::to_vec(tls).map_err(|e| format!("encoding the agent listener identity: {e}"))?;
            line.push(b'\n');
            stdin.write_all(&line).await.map_err(|e| format!("handing over the agent listener identity: {e}"))?;
        }

        stdin.flush().await.map_err(|e| format!("handing over the secret: {e}"))?;
        let mut line = String::new();
        let ready = tokio::time::timeout(READY_WAIT, BufReader::new(stdout).read_line(&mut line)).await;
        match ready {
            Ok(Ok(n)) if n > 0 => {}
            Ok(_) => return Err("the worker exited before it was ready".into()),
            Err(_) => return Err("the worker did not report ready in time".into()),
        }

        let endpoint = line.trim().strip_prefix(READY_PREFIX).ok_or("the worker sent an unexpected first line")?;

        Ok((child, stdin, endpoint.to_owned()))
    }

    async fn audit_restart(&self, reason: RestartReason, detail: Option<&str>) {
        let details = serde_json::json!({ "reason": reason, "detail": detail });
        let ev = AuditEvent::new("system:forge", AUDIT_WORKER_RESTART, EntityRef::platform(), AuditOutcome::Success)
            .with_details(details);

        if let Err(e) = self.d.audit.record(ev).await {
            tracing::error!(error = %e, "audit write failed");
        }
    }

    /// Runs the worker until shutdown, restarting it as needed.
    pub async fn run(self: Arc<Self>, mut shutdown: watch::Receiver<bool>) {
        let Some(config) = self.d.config.clone() else { return };
        let mut attempt = 0u32;

        loop {
            // Without the binary, wait for it instead of failing every start.
            if !binary::installed(&config.binary).await {
                self.binary_missing(&config);

                if !binary::wait_installed(&config.binary, binary::RECHECK_EVERY, &mut shutdown).await {
                    self.set(|s| s.status = WorkerStatus::Stopped);
                    return;
                }

                self.binary_found(&config);
                attempt = 0;
            }

            let started = std::time::Instant::now();
            let ended = self.run_once(&config, &mut shutdown).await;
            self.d.client.disconnect();
            self.set(|s| {
                s.pid = None;
                s.rss_bytes = None;
                s.started_at = None;
            });

            let (reason, detail) = match ended {
                Ended::Shutdown => {
                    self.set(|s| s.status = WorkerStatus::Stopped);
                    return;
                }
                Ended::Incompatible(why) => {
                    tracing::error!(error = %why, "the analytics worker is incompatible; not restarting it");
                    self.set(|s| {
                        s.status = WorkerStatus::Incompatible;
                        s.last_error = Some(why);
                    });
                    let _ = shutdown.changed().await;

                    return;
                }
                Ended::Restart(reason, detail) => (reason, detail),
            };

            if started.elapsed() > HEALTHY_RUN {
                attempt = 0;
            }

            let now = self.d.clock.now().0;
            self.set(|s| {
                s.status = WorkerStatus::Restarting;
                s.restarts += 1;
                s.last_restart_at = Some(now);
                s.last_restart_reason = Some(reason);

                if detail.is_some() {
                    s.last_error.clone_from(&detail);
                }
            });
            tracing::warn!(?reason, detail = detail.as_deref().unwrap_or(""), "restarting the analytics worker");
            self.audit_restart(reason, detail.as_deref()).await;
            let wait = BACKOFF.ceiling(attempt);
            attempt = attempt.saturating_add(1);
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                _ = shutdown.changed() => {
                    self.set(|s| s.status = WorkerStatus::Stopped);
                    return;
                }
            }
        }
    }

    /// The binary is missing: one error with the path and the fix, and the
    /// state analytics calls and the status page report.
    fn binary_missing(&self, config: &SupervisorConfig) {
        let path = config.binary.display().to_string();
        let why = forge_core::analytics::AnalyticsError::WorkerMissing(path.clone()).to_string();

        tracing::error!(path = %path, "{why}");
        self.d.client.set_missing(Some(path));
        self.set(|s| {
            s.status = WorkerStatus::BinaryMissing;
            s.last_error = Some(why);
        });
    }

    /// The binary appeared: start it as usual.
    fn binary_found(&self, config: &SupervisorConfig) {
        tracing::info!(path = %config.binary.display(), "analytics worker binary found; starting it");
        self.d.client.set_missing(None);
        self.set(|s| s.last_error = None);
    }

    /// One run: start, connect, watch, stop.
    async fn run_once(&self, config: &SupervisorConfig, shutdown: &mut watch::Receiver<bool>) -> Ended {
        self.set(|s| s.status = WorkerStatus::Starting);
        let secret = forge_secrets::crypto::random_token::<32>();

        // A fresh listener certificate at every start (D-145).
        let generation = config.listener_certs.as_ref().map_or(0, |c| c.generation());

        let cert = match config.listener_certs.as_ref().map(|c| c.issue(self.d.clock.now())).transpose() {
            Ok(c) => c,
            Err(e) => return Ended::Restart(RestartReason::StartFailed, Some(format!("listener certificate: {e}"))),
        };

        self.listener_cert.started(cert.as_ref(), generation);

        let (mut child, stdin, endpoint) = match Self::start(config, &secret, cert.as_ref().map(|c| &c.tls)).await {
            Ok(x) => x,
            Err(e) => return Ended::Restart(RestartReason::StartFailed, Some(e)),
        };

        let pid = child.id();
        self.d.client.connect_to(endpoint, secret);

        match self.d.client.ping(PING_WAIT).await {
            Ok(_) => {}
            Err(CallError::Worker(e @ WorkerError::ProtocolMismatch { .. })) => {
                stop(child, stdin).await;
                return Ended::Incompatible(e.to_string());
            }
            Err(e) => {
                stop(child, stdin).await;
                return Ended::Restart(RestartReason::StartFailed, Some(e.to_string()));
            }
        }

        // The worker started with the tuning in its configuration file;
        // send the current one in case it changed since.
        let current = *self.d.tuning.borrow();
        if let Err(e) = self.d.client.set_tuning(current).await {
            tracing::warn!(error = %e, "sending the analytics settings to the worker failed");
        }

        self.d.maps.nudge();
        let now = self.d.clock.now().0;
        self.set(|s| {
            s.status = WorkerStatus::Running;
            s.pid = pid;
            s.started_at = Some(now);
        });
        tracing::info!(pid = ?pid, "analytics worker running");
        let ended = self.watch(config, &mut child, pid, shutdown).await;
        stop(child, stdin).await;

        ended
    }

    /// Sends the running worker a new listener certificate once the current
    /// one is due (D-145). A failure shows in the worker's `last_error`; with
    /// less than a day left the worker is restarted, which hands it a fresh
    /// certificate on its standard input.
    async fn renew_listener_cert(&self, config: &SupervisorConfig) -> Option<Ended> {
        let certs = config.listener_certs.as_ref()?;
        let (client, now) = (&self.d.client, self.d.clock.now());
        if let Renewal::Failed(e) = self.listener_cert.renew(certs.as_ref(), now, |tls| client.set_agent_tls(tls)).await
        {
            let e = format!("listener certificate renewal: {e}");
            self.set(|s| s.last_error = Some(e.clone()));

            if self.listener_cert.expiring(now) {
                return Some(Ended::Restart(RestartReason::Unresponsive, Some(e)));
            }
        }

        None
    }

    /// Watches a running worker until it must be restarted or shutdown.
    async fn watch(
        &self,
        config: &SupervisorConfig,
        child: &mut Child,
        pid: Option<u32>,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Ended {
        let mut tuning = self.d.tuning.clone();
        let mut missed = 0;

        loop {
            tokio::select! {
                status = child.wait() => {
                    let detail = status.map_or_else(|e| e.to_string(), |s| s.to_string());
                    return Ended::Restart(RestartReason::Exited, Some(detail));
                }
                _ = shutdown.changed() => return Ended::Shutdown,
                changed = tuning.changed() => {
                    if changed.is_ok() {
                        let t = *tuning.borrow_and_update();
                        if let Err(e) = self.d.client.set_tuning(t).await {
                            tracing::warn!(error = %e, "sending the analytics settings to the worker failed");
                        }
                    }
                }
                () = tokio::time::sleep(CHECK_EVERY) => {
                    if let Some(ended) = self.renew_listener_cert(config).await {
                        return ended;
                    }
                    if self.d.client.ping(PING_WAIT).await.is_ok() {
                        missed = 0;
                    } else {
                        missed += 1;
                        if missed >= MAX_MISSED_PINGS {
                            return Ended::Restart(RestartReason::Unresponsive, Some(format!("{missed} pings unanswered")));
                        }
                    }
                    let used = match pid { Some(p) => rss(p).await, None => None };
                    self.set(|s| s.rss_bytes = used);
                    if let (Some(used), Some(limit)) = (used, config.memory_limit_bytes)
                        && used > limit
                    {
                        let mib = |b: u64| b / (1024 * 1024);
                        return Ended::Restart(
                            RestartReason::MemoryLimit,
                            Some(format!("{} MiB resident, limit {} MiB", mib(used), mib(limit))),
                        );
                    }
                }
            }
        }
    }
}

/// Closes stdin (the worker flushes and exits), then kills it after [`STOP_WAIT`].
async fn stop(mut child: Child, stdin: ChildStdin) {
    drop(stdin);

    if tokio::time::timeout(STOP_WAIT, child.wait()).await.is_err() {
        tracing::warn!("the analytics worker did not stop in time; killing it");
        let _ = child.start_kill();
        let _ = tokio::time::timeout(Duration::from_secs(5), child.wait()).await;
    }
}
