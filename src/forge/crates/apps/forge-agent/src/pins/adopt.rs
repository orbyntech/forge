//! The root helper's adoption of an enrollment's staged pin set.

use std::path::Path;

use crate::error::{AgentError, AgentResult};

use super::{PinError, load, lock, path, root_owned, save, staged_path};

/// What [`adopt_staged`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Adoption {
    /// No staged set.
    NothingStaged,
    /// The staged set became the pin file; it holds this many keys.
    Adopted(usize),
    /// A pin file already existed and was kept; the staged set was dropped.
    KeptExisting,
}

/// `forge-agent-helper pin` (root, right after a fresh enrollment, the
/// moment it also trusts `identity.json`, D-068): turns the staged pin set
/// at `staged` into the pin file at `system`, only when no pin file exists
/// yet. An existing set is never replaced from the agent-writable staged
/// file. The staged file is checked like the pin file (size, keys,
/// fingerprints) and removed once handled; an invalid one is left in place
/// and reported. Blocking.
pub fn adopt_staged(staged: &Path, system: &Path) -> Result<Adoption, PinError> {
    let shown = staged.display().to_string();

    match std::fs::symlink_metadata(staged) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Adoption::NothingStaged),
        Err(e) => return Err(PinError::Io(shown, e.to_string())),
        Ok(_) => {}
    }

    let _lock = lock(system)?;

    let outcome = match std::fs::symlink_metadata(system) {
        Ok(_) => Adoption::KeptExisting,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let set = load(staged)?;
            if !set.is_empty() {
                save(system, &set)?;
            }

            Adoption::Adopted(set.server_keys.len())
        }
        Err(e) => return Err(PinError::Io(system.display().to_string(), e.to_string())),
    };

    std::fs::remove_file(staged).map_err(|e| PinError::Io(shown, e.to_string()))?;

    Ok(outcome)
}

/// Fails when the pins of `state_dir` live in the root-owned
/// [`SYSTEM_DIR`], that file is missing, and an enrollment's set is still
/// staged: the agent would otherwise start without pins and fall back to
/// the CA and host name. Blocking.
pub fn check_adopted(state_dir: &Path) -> AgentResult<()> {
    check_adopted_at(&path(state_dir), &staged_path(state_dir), root_owned(state_dir))
}

pub(super) fn check_adopted_at(system: &Path, staged: &Path, root_owned: bool) -> AgentResult<()> {
    if root_owned && !system.exists() && staged.exists() {
        return Err(AgentError::not_found(format!(
            "the pins of this enrollment are staged in {} but {} does not exist; run 'forge-agent-helper pin' as root to adopt them",
            staged.display(),
            system.display()
        )));
    }

    Ok(())
}
