//! Limits, the node's OS and the location of Forge's trash and revision store.

use std::sync::OnceLock;

use forge_core::files::NodeOs;

/// A directory with more entries than this is listed partially.
pub(super) const MAX_DIR_ENTRIES: usize = 100_000;
/// Copies (and cross-filesystem moves) larger than this are refused.
pub(super) const MAX_COPY_BYTES: u64 = 1024 * 1024 * 1024;
pub(super) const MAX_COPY_ENTRIES: usize = 10_000;
/// Recursive deletes stop after this many entries.
pub(super) const MAX_DELETE_ENTRIES: usize = 200_000;
/// Trash entries older than this are purged whenever something is trashed.
pub(super) const TRASH_DAYS: i64 = 30;
/// Total trash size kept; the oldest entries go first.
pub(super) const TRASH_BYTES: u64 = 10 * 1024 * 1024 * 1024;
pub(super) const REVISION_DAYS: i64 = 30;

static STORE_OVERRIDE: OnceLock<std::path::PathBuf> = OnceLock::new();

/// Moves Forge's trash and revision store for this process (integration
/// tests). The first call wins; production agents never call it.
#[doc(hidden)]
pub fn store_override(dir: &std::path::Path) {
    let _ = STORE_OVERRIDE.set(dir.to_path_buf());
}

/// Forge's private store for trash and revisions, in the agent's protected
/// data directory.
pub(crate) fn store_dir_or(default: &str) -> std::path::PathBuf {
    STORE_OVERRIDE.get().cloned().unwrap_or_else(|| std::path::PathBuf::from(default))
}

#[cfg(unix)]
pub(super) const OS: NodeOs = NodeOs::Linux;
#[cfg(windows)]
pub(super) const OS: NodeOs = NodeOs::Windows;
