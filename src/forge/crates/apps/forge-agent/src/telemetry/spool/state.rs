//! The spool's types, its shared state and the file-name helpers.

use std::collections::VecDeque;
#[cfg(unix)]
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicU64;
use std::sync::{Arc, Mutex};

use forge_core::spool::{Counts, FileName, SUFFIX};
use tokio::sync::Notify;

use super::{FreeDisk, Limits};

pub(super) const MIB: u64 = 1024 * 1024;
pub(super) const TMP: &str = ".tmp";
pub(super) const READY: &str = ".ready";
pub(super) const ACKED: &str = ".acked";

/// Why the spool does not take a row.
#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum SpoolError {
    #[error("the spool is full")]
    Full,
    #[error("the spool's disk is below its free-space floor")]
    DiskLow,
    #[error("spool i/o: {0}")]
    Io(String),
}

impl From<io::Error> for SpoolError {
    fn from(e: io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

/// A sealed file waiting for upload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReadyFile {
    /// `<node>-<file id>`.
    pub stem: String,
    pub path: PathBuf,
    pub bytes: u64,
    /// When the file was started, epoch ms (from its UUIDv7 id).
    pub created_ms: i64,
}

#[derive(Debug, Default)]
pub(super) struct Counters {
    pub(super) dropped_files: AtomicU64,
    pub(super) dropped_bytes: AtomicU64,
    pub(super) uploaded_files: AtomicU64,
    pub(super) refused_requests: AtomicU64,
}

#[derive(Debug)]
pub(super) struct Inner {
    pub(super) limits: Limits,
    pub(super) buf: Vec<u8>,
    pub(super) counts: Counts,
    /// When the buffer took its first row, epoch ms.
    pub(super) opened_ms: Option<i64>,
    pub(super) ready: VecDeque<ReadyFile>,
    pub(super) ready_bytes: u64,
}

/// What [`Spool::open`] found from a previous run.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Recovery {
    /// Unfinished `.tmp` files removed.
    pub tmp_removed: u64,
    /// `.acked` files deleted.
    pub acked_removed: u64,
    /// Ready files kept for upload.
    pub ready: u64,
    /// Ready files dropped (age or cap).
    pub dropped: u64,
}

/// The spool of one node.
#[derive(Debug)]
pub struct Spool {
    pub(super) dir: PathBuf,
    pub(super) node: uuid::Uuid,
    pub(super) inner: Mutex<Inner>,
    pub(super) free: Arc<dyn FreeDisk>,
    pub(super) counters: Counters,
    /// Signalled when a file is sealed.
    pub(super) sealed: Notify,
}

pub(super) fn file_name(stem: &str, stage: &str) -> String {
    format!("{stem}{SUFFIX}{stage}")
}

/// Creation time from a UUIDv7 file id (its first 48 bits, epoch ms).
pub(super) fn created_ms(id: &str) -> Option<i64> {
    i64::from_str_radix(id.get(..12)?, 16).ok()
}

#[cfg(unix)]
pub(super) fn sync_dir(dir: &Path) -> io::Result<()> {
    File::open(dir)?.sync_all()
}

#[cfg(not(unix))]
#[allow(clippy::unnecessary_wraps, reason = "same signature as the Unix version")]
pub(super) fn sync_dir(_dir: &Path) -> io::Result<()> {
    Ok(())
}

/// Splits `<stem>.ndjson.zst<stage>` into the stem and the stage.
pub(super) fn parse_entry(name: &str) -> Option<(&str, &str)> {
    let at = name.find(SUFFIX)?;
    let (stem, rest) = name.split_at(at);
    let stage = &rest[SUFFIX.len()..];
    FileName::parse(stem)?;

    Some((stem, stage))
}
