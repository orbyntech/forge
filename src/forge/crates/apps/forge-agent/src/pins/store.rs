//! Reading, writing and locking the pin file, and applying a signed announcement to it.

use std::path::{Path, PathBuf};

use forge_proto::messages::SignedServerKeys;

#[cfg(unix)]
use super::SYSTEM_DIR;
use super::{FILE, LOCK_FILE, MAX_FILE, PinError, PinSet};

/// Reads the pin set; a missing file is an empty set. Blocking.
pub fn load(path: &Path) -> Result<PinSet, PinError> {
    let shown = path.display().to_string();

    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(PinSet::default()),
        Err(e) => return Err(PinError::Io(shown, e.to_string())),
        Ok(m) if !m.is_file() => return Err(PinError::Io(shown, "not a regular file".into())),
        Ok(m) if m.len() > MAX_FILE => return Err(PinError::Io(shown, format!("larger than {MAX_FILE} bytes"))),
        Ok(_) => {}
    }

    let raw = crate::updates::self_update::read_nofollow(path, MAX_FILE)
        .ok_or_else(|| PinError::Io(shown.clone(), "not readable".into()))?;

    PinSet::parse(&String::from_utf8_lossy(&raw), &shown)
}

/// Writes the pin set (readable by everyone, writable by its owner),
/// creating its folder. Blocking.
pub fn save(path: &Path, set: &PinSet) -> Result<(), PinError> {
    let shown = path.display().to_string();

    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| PinError::Io(dir.display().to_string(), e.to_string()))?;
        #[cfg(unix)]
        if dir == Path::new(SYSTEM_DIR) {
            use std::os::unix::fs::PermissionsExt;
            let meta = std::fs::symlink_metadata(dir).map_err(|e| PinError::Io(SYSTEM_DIR.into(), e.to_string()))?;
            if !meta.is_dir() {
                return Err(PinError::Io(SYSTEM_DIR.into(), "not a directory".into()));
            }

            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| PinError::Io(SYSTEM_DIR.into(), e.to_string()))?;
        }
    }

    crate::updates::self_update::write_nofollow(path, set.to_toml()?.as_bytes())
        .map_err(|e| PinError::Io(shown, e.into()))
}

/// The lock file next to the pin file at `path`.
fn lock_path(path: &Path) -> PathBuf {
    path.with_file_name(LOCK_FILE)
}

/// An exclusive lock on the pin file, held while it lives. Every writer
/// that loads, changes and saves the set (the root helper, the agent where
/// it owns the file, `forge-agent pins`) holds it, so none overwrites
/// another's change.
#[derive(Debug)]
pub struct PinLock {
    _file: std::fs::File,
}

/// Takes the pin file's lock, waiting for another writer. Blocking.
pub fn lock(path: &Path) -> Result<PinLock, PinError> {
    let lp = lock_path(path);
    let shown = lp.display().to_string();

    if let Some(dir) = lp.parent() {
        std::fs::create_dir_all(dir).map_err(|e| PinError::Io(dir.display().to_string(), e.to_string()))?;
    }

    let mut opts = std::fs::OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o644).custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0));
    }
    let f = opts.open(&lp).map_err(|e| PinError::Io(shown.clone(), e.to_string()))?;
    f.lock().map_err(|e| PinError::Io(shown, e.to_string()))?;

    Ok(PinLock { _file: f })
}

/// Loads the set under [`lock`], lets `change` modify it, and saves it when
/// `change` reports a change. Returns what `change` returned. Blocking.
pub fn update<T>(
    path: &Path,
    change: impl FnOnce(&mut PinSet) -> Result<(bool, T), PinError>,
) -> Result<(bool, T), PinError> {
    let _lock = lock(path)?;
    let mut set = load(path)?;
    let (changed, out) = change(&mut set)?;
    if changed {
        save(path, &set)?;
    }

    Ok((changed, out))
}

/// `forge-agent pins reset`: moves an unreadable pin file aside to
/// `pins.toml.bad-<now_ms>`, leaving no pins, under [`lock`]. Returns the
/// backup, or `None` when the file is missing or readable (nothing to
/// reset). Blocking.
pub fn reset(path: &Path, now_ms: i64) -> Result<Option<PathBuf>, PinError> {
    let _lock = lock(path)?;

    match std::fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(PinError::Io(path.display().to_string(), e.to_string())),
        Ok(_) => {}
    }

    if load(path).is_ok() {
        return Ok(None);
    }

    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| FILE.to_owned());
    let backup = path.with_file_name(format!("{name}.bad-{now_ms}"));
    std::fs::rename(path, &backup).map_err(|e| PinError::Io(path.display().to_string(), e.to_string()))?;

    Ok(Some(backup))
}

/// Checks a key announcement against Forge's command key and this node's
/// id, then applies it to the pin file at `path`. Used by the root helper
/// and, where the agent owns the file, by the agent itself. Blocking.
pub fn apply_signed(
    path: &Path,
    signed: &SignedServerKeys,
    command_public_key: &[u8],
    server_id: &str,
    now: forge_core::Timestamp,
) -> Result<bool, PinError> {
    let keys = forge_proto::verify_server_keys(command_public_key, signed, server_id, now)
        .map_err(|e| PinError::Announcement(e.to_string()))?;
    Ok(update(path, |set| Ok((set.apply_verified(&keys, now.0)?, ())))?.0)
}
