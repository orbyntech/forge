//! Run options and the runner that hands checks to confined workers.

use super::*;

/// How runs are started (tests point the worker at a copy of the
/// helper that the app's account can execute; production uses
/// [`Default`]).
#[derive(Debug, Clone, Default)]
#[doc(hidden)]
pub struct RunOptions {
    /// The helper binary to start as `health-worker` (default: this one).
    pub worker_exe: Option<PathBuf>,
    /// Lets the worker run without Landlock. Exists only in builds
    /// with the `test-unconfined` feature, which the root test of a
    /// kernel without Landlock uses; release builds do not have it.
    #[cfg(feature = "test-unconfined")]
    pub allow_unconfined: bool,
}

impl RunOptions {
    #[cfg(feature = "test-unconfined")]
    pub(crate) const fn unconfined(&self) -> bool {
        self.allow_unconfined
    }

    #[cfg(not(feature = "test-unconfined"))]
    #[allow(clippy::unused_self, reason = "one signature with the test build")]
    pub(crate) const fn unconfined(&self) -> bool {
        false
    }
}

/// One check's place: whether it runs now, and when it last started.
#[derive(Debug)]
pub(crate) struct Place {
    pub(crate) active: bool,
    pub(crate) started: Instant,
}

/// The helper's state for command checks: the signed policies' folder,
/// who runs now, and the runs that could not be ended. One per helper
/// process, owned by its serve loop.
#[derive(Debug)]
pub struct Runner {
    pub(crate) dir: PathBuf,
    pub(crate) opts: RunOptions,
    pub(crate) node: Arc<Semaphore>,
    pub(crate) apps: Mutex<HashMap<String, Arc<Semaphore>>>,
    pub(crate) places: Arc<Mutex<HashMap<String, Place>>>,
    pub(crate) stuck: Arc<crate::docker::StuckRuns>,
}

/// Holds a check's place while it runs, so it cannot overlap itself.
pub(crate) struct Running {
    pub(crate) places: Arc<Mutex<HashMap<String, Place>>>,
    pub(crate) key: String,
}

impl Drop for Running {
    fn drop(&mut self) {
        if let Ok(mut all) = self.places.lock()
            && let Some(p) = all.get_mut(&self.key)
        {
            p.active = false;
        }
    }
}

impl Runner {
    #[must_use]
    pub fn new(dir: PathBuf) -> Self {
        Self::with_options(dir, RunOptions::default())
    }

    #[doc(hidden)]
    #[must_use]
    pub fn with_options(dir: PathBuf, opts: RunOptions) -> Self {
        Self {
            dir,
            opts,
            node: Arc::new(Semaphore::new(MAX_RUNNING)),
            apps: Mutex::new(HashMap::new()),
            places: Arc::new(Mutex::new(HashMap::new())),
            stuck: Arc::new(crate::docker::StuckRuns::default()),
        }
    }

    /// Takes the check's place, or says why not: it runs now, or it
    /// started less than [`MIN_INTERVAL`] ago.
    pub(crate) fn enter(&self, key: String, now: Instant) -> Result<Running, Refusal> {
        // The lock is released before a `Running` exists: its `Drop`
        // takes the lock, and must only ever free a place it took.
        {
            let mut all = self.places.lock().map_err(|_| Refusal::WorkerFailed)?;

            // Places of checks that are gone do not pile up.
            all.retain(|_, p| p.active || now.saturating_duration_since(p.started) < Duration::from_secs(3600));

            match all.get_mut(&key) {
                Some(p) if p.active => return Err(Refusal::Busy),
                Some(p) if now.saturating_duration_since(p.started) < MIN_INTERVAL => {
                    return Err(Refusal::Throttled);
                }
                Some(p) => *p = Place { active: true, started: now },
                None => {
                    all.insert(key.clone(), Place { active: true, started: now });
                }
            }
        }

        Ok(Running { places: self.places.clone(), key })
    }

    /// The app's limit of running checks.
    pub(crate) fn app_limit(&self, r: &CheckRef) -> Result<Arc<Semaphore>, Refusal> {
        let mut apps = self.apps.lock().map_err(|_| Refusal::WorkerFailed)?;

        // Limits nobody holds are dropped; a new one starts full.
        apps.retain(|_, s| Arc::strong_count(s) > 1);
        let s =
            apps.entry(format!("{}/{}", r.environment, r.app)).or_insert_with(|| Arc::new(Semaphore::new(MAX_PER_APP)));

        Ok(s.clone())
    }

    /// Waits up to [`QUEUE_WAIT`] for a place of the app and of the node.
    pub(crate) async fn queue(&self, r: &CheckRef) -> Result<(OwnedSemaphorePermit, OwnedSemaphorePermit), Refusal> {
        let app = self.app_limit(r)?;
        let both = async {
            let a = app.acquire_owned().await.ok()?;
            let n = self.node.clone().acquire_owned().await.ok()?;
            Some((a, n))
        };

        match tokio::time::timeout(QUEUE_WAIT, both).await {
            Ok(Some(permits)) => Ok(permits),
            Ok(None) | Err(_) => Err(Refusal::Throttled),
        }
    }

    /// Runs the check `r` names. Never fails: every problem is an
    /// [`ExecResult`].
    pub async fn run(&self, r: &CheckRef) -> ExecResult {
        let (dir, wanted, now_ms) = (self.dir.clone(), r.clone(), SystemClock.now().0);
        let found = tokio::task::spawn_blocking(move || lookup(&dir, &wanted, now_ms)).await;
        let (runtime, check, slot) = match found {
            Ok(Ok(f)) => f,
            Ok(Err(why)) => return ExecResult::Refused { why },
            Err(_) => return ExecResult::Refused { why: Refusal::WorkerFailed },
        };

        let _running = match self.enter(r.key(), Instant::now()) {
            Ok(place) => place,
            Err(why) => return ExecResult::Refused { why },
        };

        let _permits = match self.queue(r).await {
            Ok(p) => p,
            Err(why) => return ExecResult::Refused { why },
        };

        match runtime {
            Runtime::Systemd => native(r, &check, &self.opts).await,
            Runtime::Container => container(r, &check, &slot, &self.stuck).await,
        }
    }
}
