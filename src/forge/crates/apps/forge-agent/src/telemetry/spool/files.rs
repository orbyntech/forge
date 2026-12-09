//! Dropping, expiring, acknowledging and reporting the ready files.

use std::fs;
use std::io;
use std::sync::atomic::Ordering;

use forge_proto::messages::SpoolStatus;

use super::*;

impl Spool {
    pub(super) fn count_drop(&self, bytes: u64) {
        self.counters.dropped_files.fetch_add(1, Ordering::Relaxed);
        self.counters.dropped_bytes.fetch_add(bytes, Ordering::Relaxed);
    }

    /// Drops the oldest ready file; false when there is none.
    pub(super) fn drop_oldest_locked(&self, inner: &mut Inner) -> bool {
        let Some(f) = inner.ready.pop_front() else { return false };
        inner.ready_bytes = inner.ready_bytes.saturating_sub(f.bytes);

        if let Err(e) = fs::remove_file(&f.path)
            && e.kind() != io::ErrorKind::NotFound
        {
            tracing::warn!(file = %f.stem, error = %e, "removing a dropped spool file failed");
        }

        self.count_drop(f.bytes);
        tracing::warn!(file = %f.stem, bytes = f.bytes, "spool full: dropped the oldest file");

        true
    }

    /// Drops the oldest files until `incoming` more bytes fit under the cap.
    pub(super) fn enforce_cap_locked(&self, inner: &mut Inner, incoming: u64) -> u64 {
        let mut dropped = 0;

        while inner.ready_bytes + incoming > inner.limits.max_bytes && self.drop_oldest_locked(inner) {
            dropped += 1;
        }

        dropped
    }

    pub(super) fn expire_locked(&self, inner: &mut Inner, now_ms: i64) -> u64 {
        let mut dropped = 0;

        while inner.ready.front().is_some_and(|f| now_ms - f.created_ms > inner.limits.max_age_ms) {
            self.drop_oldest_locked(inner);
            dropped += 1;
        }

        dropped
    }

    /// The oldest ready file.
    #[must_use]
    pub fn oldest(&self) -> Option<ReadyFile> {
        self.lock().ready.front().cloned()
    }

    /// The worker stored `stem`: rename it acked, then delete it.
    pub fn ack(&self, stem: &str) -> io::Result<()> {
        self.remove(stem, true)
    }

    /// The worker refused `stem` for good (too large, unreadable): drop it.
    pub fn reject(&self, stem: &str) -> io::Result<()> {
        self.remove(stem, false)
    }

    fn remove(&self, stem: &str, acked: bool) -> io::Result<()> {
        let mut inner = self.lock();
        let Some(at) = inner.ready.iter().position(|f| f.stem == stem) else { return Ok(()) };
        let f = inner.ready.remove(at).ok_or_else(|| io::Error::other("spool index"))?;
        inner.ready_bytes = inner.ready_bytes.saturating_sub(f.bytes);

        // Counted while the lock is held, so a status read never sees the
        // file gone from the queue without it counted as uploaded: the
        // worker has stored it, deleting the local copy below is cleanup.
        if acked {
            self.counters.uploaded_files.fetch_add(1, Ordering::Relaxed);
        }

        drop(inner);

        if acked {
            let done = self.dir.join(file_name(stem, ACKED));
            fs::rename(&f.path, &done)?;
            fs::remove_file(&done)?;
        } else {
            fs::remove_file(&f.path)?;
            self.count_drop(f.bytes);
        }

        Ok(())
    }

    /// Waits until a file is sealed.
    pub async fn sealed(&self) {
        self.sealed.notified().await;
    }

    /// The heartbeat's report.
    #[must_use]
    pub fn status(&self, now_ms: i64) -> SpoolStatus {
        let inner = self.lock();
        let c = &self.counters;

        SpoolStatus {
            files: inner.ready.len() as u64,
            bytes: inner.ready_bytes,
            dropped_files: c.dropped_files.load(Ordering::Relaxed),
            dropped_bytes: c.dropped_bytes.load(Ordering::Relaxed),
            oldest_age_secs: inner
                .ready
                .front()
                .map_or(0, |f| u64::try_from((now_ms - f.created_ms).max(0) / 1_000).unwrap_or(0)),
            uploaded_files: c.uploaded_files.load(Ordering::Relaxed),
            refused_requests: c.refused_requests.load(Ordering::Relaxed),
        }
    }

    /// Raw bytes waiting in the write buffer.
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.lock().buf.len()
    }
}
