//! The helper's collector: polls, settings and the stored cursors.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::sampling::Counters;
use super::{Buffer, Cursors, Sample, TelemetryRequest, TelemetryResponse};
use crate::error::AgentResult;

const CURSOR_FILE: &str = "container-cursors.json";
const MAX_CURSOR_FILE: u64 = 1024 * 1024;
pub(super) const STATS_EVERY: Duration = Duration::from_secs(60);
pub(super) const RETRY: Duration = Duration::from_secs(5);
pub(super) const MAX_RETRY: Duration = Duration::from_secs(120);
pub(super) const QUICK: Duration = Duration::from_secs(10);

#[derive(Debug, Default)]
pub(super) struct Shared {
    pub(super) buffer: Buffer,
    pub(super) samples: Vec<Sample>,
    pub(super) counters: HashMap<String, Counters>,
    /// The bridge gateway the log listener's port was last checked for, and when.
    pub(super) opened_for: Option<(Option<std::net::IpAddr>, Instant)>,
}

/// How often the firewall rule for the log listener is checked again.
pub(super) const FIREWALL_RECHECK: Duration = Duration::from_secs(300);

/// The collection task and the settings it runs with.
type Running = (TelemetryRequest, tokio::task::JoinHandle<()>);

/// The helper's collector. Cheap to share.
#[derive(Debug, Clone)]
pub struct Collector {
    pub(super) socket: PathBuf,
    pub(super) dir: PathBuf,
    shared: Arc<Mutex<Shared>>,
    /// The running collection and the settings it runs with.
    run: Arc<tokio::sync::Mutex<Option<Running>>>,
}

impl Collector {
    /// A collector for the Docker socket at `socket`, keeping cursors in
    /// the root-only folder `dir`. Nothing runs until the agent asks.
    #[must_use]
    pub fn new(socket: &Path, dir: &Path) -> Self {
        let committed = load_cursors(dir);
        Self {
            socket: socket.to_path_buf(),
            dir: dir.to_path_buf(),
            shared: Arc::new(Mutex::new(Shared { buffer: Buffer::new(committed), ..Shared::default() })),
            run: Arc::default(),
        }
    }

    pub(super) fn with<R>(&self, f: impl FnOnce(&mut Shared) -> R) -> R {
        f(&mut self.shared.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// One poll of the agent.
    pub async fn handle(&self, req: TelemetryRequest) -> AgentResult<TelemetryResponse> {
        req.validate()?;
        self.configure(&req).await;

        if !req.enabled {
            return Ok(TelemetryResponse::default());
        }

        let (batch, changed, samples) = self.with(|s| {
            let (b, c) = s.buffer.take(req.ack, forge_proto::messages::MAX_CONTAINER_LOG_LINES);
            (b, c, std::mem::take(&mut s.samples))
        });

        if changed {
            self.save().await;
        }

        let bridge_gateway = self.bridge_gateway().await;
        self.open_listener_port(bridge_gateway).await;

        Ok(TelemetryResponse { batch, samples, bridge_gateway })
    }

    /// Starts, restarts or stops the collection when the settings change.
    async fn configure(&self, req: &TelemetryRequest) {
        let mut run = self.run.lock().await;
        let same = run.as_ref().is_some_and(|(r, h)| {
            r.enabled == req.enabled
                && r.exclude == req.exclude
                && r.log_apps == req.log_apps
                && r.adopted == req.adopted
                && (!r.enabled || !h.is_finished())
        });

        if same {
            return;
        }

        if let Some((_, h)) = run.take() {
            h.abort();
        }

        if req.enabled {
            let me = self.clone();
            let exclude = req.exclude.clone();
            let apps = super::log_apps(req.log_apps.as_deref(), &req.adopted);
            *run = Some((req.clone(), tokio::spawn(async move { me.collect(exclude, apps).await })));
        } else {
            self.with(|s| {
                s.buffer.clear();
                s.samples.clear();
            });
            *run = Some((req.clone(), tokio::spawn(async {})));
        }
    }

    pub(super) async fn save(&self) {
        let data = self.with(|s| serde_json::to_vec(s.buffer.committed()));
        let Ok(data) = data else { return };
        let dir = self.dir.clone();
        let r = tokio::task::spawn_blocking(move || {
            crate::updates::self_update::ensure_private_dir(&dir)?;
            crate::updates::self_update::write_nofollow(&dir.join(CURSOR_FILE), &data)
        })
        .await;

        match r {
            Ok(Ok(())) => {}
            Ok(Err(e)) => eprintln!("forge-agent-helper: saving container log cursors: {e}"),
            Err(e) => eprintln!("forge-agent-helper: saving container log cursors: {e}"),
        }
    }
}

fn load_cursors(dir: &Path) -> Cursors {
    crate::updates::self_update::read_nofollow(&dir.join(CURSOR_FILE), MAX_CURSOR_FILE)
        .and_then(|raw| serde_json::from_slice(&raw).ok())
        .unwrap_or_default()
}
