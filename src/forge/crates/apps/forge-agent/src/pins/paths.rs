//! Where the pin file and an enrollment's staged set live.

use std::path::{Path, PathBuf};

use super::{FILE, STAGED_FILE, SYSTEM_DIR};

/// Where the pin file of the agent with state directory `state_dir` lives.
#[must_use]
pub fn path(state_dir: &Path) -> PathBuf {
    if root_owned(state_dir) { Path::new(SYSTEM_DIR).join(FILE) } else { state_dir.join(FILE) }
}

/// Whether the pins of `state_dir` live in the root-owned [`SYSTEM_DIR`]:
/// on Linux and macOS for the default state directory, the installer's.
#[must_use]
pub fn root_owned(state_dir: &Path) -> bool {
    cfg!(unix) && state_dir == crate::config::StatePaths::default_dir()
}

/// The staged pin set of an enrollment in `state_dir` ([`STAGED_FILE`]).
#[must_use]
pub fn staged_path(state_dir: &Path) -> PathBuf {
    state_dir.join(STAGED_FILE)
}

/// Where an enrollment writes its pin set: the pin file itself, unless it
/// lives in the root-owned [`SYSTEM_DIR`] and the enrollment does not run
/// as root (the installer enrolls as the agent user). The set is then
/// staged in the state directory for `forge-agent-helper pin` to adopt.
#[must_use]
pub fn enrollment_target(state_dir: &Path, is_root: bool) -> PathBuf {
    if root_owned(state_dir) && !is_root { staged_path(state_dir) } else { path(state_dir) }
}
