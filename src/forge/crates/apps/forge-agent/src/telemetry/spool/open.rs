//! Opening and recovering the spool, its limits and admission.

use std::fs;
use std::io;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};

use forge_core::spool::{Counts, FileName};
use tokio::sync::Notify;

use super::*;

impl Spool {
    /// Opens (creating it, mode 0700) the spool in `dir` and recovers what
    /// a previous run left: see the module documentation.
    pub fn open(
        dir: &Path,
        node: uuid::Uuid,
        limits: Limits,
        free: Arc<dyn FreeDisk>,
        now_ms: i64,
    ) -> io::Result<(Self, Recovery)> {
        fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
        let mut rec = Recovery::default();
        let mut ready = Vec::new();

        for entry in fs::read_dir(dir)? {
            let entry = entry?;
            let name = entry.file_name();
            let Some((stem, stage)) = name.to_str().and_then(parse_entry) else { continue };
            match stage {
                TMP => {
                    fs::remove_file(entry.path())?;
                    rec.tmp_removed += 1;
                }
                ACKED => {
                    fs::remove_file(entry.path())?;
                    rec.acked_removed += 1;
                }
                READY => {
                    let id = FileName::parse(stem).map(|n| n.id).unwrap_or_default();
                    ready.push(ReadyFile {
                        stem: stem.to_owned(),
                        path: entry.path(),
                        bytes: entry.metadata()?.len(),
                        created_ms: created_ms(&id).unwrap_or(now_ms),
                    });
                }
                _ => {}
            }
        }

        ready.sort_by(|a, b| a.stem.cmp(&b.stem));
        let ready_bytes = ready.iter().map(|f| f.bytes).sum();
        let spool = Self {
            dir: dir.to_path_buf(),
            node,
            inner: Mutex::new(Inner {
                limits,
                buf: Vec::new(),
                counts: Counts::default(),
                opened_ms: None,
                ready: ready.into(),
                ready_bytes,
            }),
            free,
            counters: Counters::default(),
            sealed: Notify::new(),
        };

        {
            let mut inner = spool.lock();
            rec.dropped += spool.expire_locked(&mut inner, now_ms);
            rec.dropped += spool.enforce_cap_locked(&mut inner, 0);
            rec.ready = inner.ready.len() as u64;
        }

        if rec != Recovery::default() {
            tracing::info!(?rec, "spool recovered");
        }

        Ok((spool, rec))
    }

    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    #[must_use]
    pub fn limits(&self) -> Limits {
        self.lock().limits
    }

    /// Applies new limits from the node settings.
    pub fn set_limits(&self, limits: Limits) {
        self.lock().limits = limits;
    }

    pub(super) fn below_floor(&self, limits: &Limits) -> bool {
        self.free.free(&self.dir).is_some_and(|f| f < limits.min_free_bytes)
    }

    /// Whether the listener may append: the spool is under its cap and its
    /// disk above the floor.
    pub fn accepting(&self) -> Result<(), SpoolError> {
        let limits = {
            let inner = self.lock();
            if inner.ready_bytes + inner.buf.len() as u64 >= inner.limits.max_bytes {
                return Err(SpoolError::Full);
            }

            inner.limits
        };

        if self.below_floor(&limits) {
            return Err(SpoolError::DiskLow);
        }

        Ok(())
    }

    /// Counts a listener request refused with 429.
    pub fn count_refused(&self) {
        self.counters.refused_requests.fetch_add(1, Ordering::Relaxed);
    }
}
