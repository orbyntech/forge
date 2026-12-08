//! The intent marker, the update lock, installing files and recovery.

use std::path::{Path, PathBuf};

use forge_proto::messages::RefusalCode;
use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};
use crate::executor::CommandError;

use super::*;

/// The intent marker: written before the first binary is replaced, removed
/// after the pending marker is written. A helper that finds it finishes or
/// undoes the swap by the files' hashes ([`recover_in`]).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Intent {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) files: Vec<IntentFile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct IntentFile {
    pub(crate) path: PathBuf,
    /// The hash before the swap; `None` when the file did not exist.
    pub(crate) old: Option<String>,
    pub(crate) new: String,
}

pub(crate) const INTENT: &str = "update-intent.json";
pub(crate) const LOCK: &str = "update.lock";

/// Held while an update runs: one at a time per node, across helper
/// processes (`flock` on `update.lock`, released when dropped).
pub(crate) struct UpdateLock {
    pub(crate) _file: std::fs::File,
}

impl UpdateLock {
    pub(crate) fn acquire(state: &Path) -> Result<Self, CommandError> {
        let path = state.join(LOCK);
        let file = std::fs::OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(&path)
            .map_err(|e| AgentError::io(path.display().to_string(), e))?;

        #[cfg(unix)]
        rustix::fs::flock(&file, rustix::fs::FlockOperation::NonBlockingLockExclusive)
            .map_err(|_| CommandError::refused(RefusalCode::Busy, "another agent update is running on this node"))?;
        Ok(Self { _file: file })
    }
}

/// The hash of `p`, `None` when it does not exist.
pub(crate) fn hash_of(p: &Path) -> AgentResult<Option<String>> {
    match sha256_nofollow(p, MAX_BYTES) {
        Ok((h, _)) => Ok(Some(h)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(AgentError::io(p.display().to_string(), e)),
    }
}

/// Flushes a folder's entries (renames) to disk.
pub(crate) fn sync_dir(dir: &Path) -> AgentResult<()> {
    #[cfg(unix)]
    std::fs::File::open(dir).and_then(|d| d.sync_all()).map_err(|e| AgentError::io(dir.display().to_string(), e))?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Installs `src` at `dst` (expected hash `want`), keeping the current file
/// as `dst.prev`: a copy to `dst.new` in the same folder, fsync, a second
/// hash, then one rename and an fsync of the folder.
pub(crate) fn install_file(src: &Path, dst: &Path, want: &str) -> AgentResult<()> {
    use std::io::Write as _;
    let new = sibling(dst, ".new");
    let _ = std::fs::remove_file(&new);

    {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o755).custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0));
        }
        let mut out = opts.open(&new).map_err(|e| AgentError::io(new.display().to_string(), e))?;
        let data = std::fs::read(src).map_err(|e| AgentError::io(src.display().to_string(), e))?;
        out.write_all(&data).and_then(|()| out.sync_all()).map_err(|e| AgentError::io(new.display().to_string(), e))?;
    }

    if hash_of(&new)?.as_deref() != Some(want) {
        let _ = std::fs::remove_file(&new);
        return Err(AgentError::failed(format!("{}: the copy does not match the checksum", new.display())));
    }

    let old = prev(dst);
    let _ = std::fs::remove_file(&old);

    if dst.exists() && std::fs::hard_link(dst, &old).is_err() {
        std::fs::copy(dst, &old).map_err(|e| AgentError::failed(format!("backup {}: {e}", dst.display())))?;
    }

    std::fs::rename(&new, dst).map_err(|e| AgentError::io(dst.display().to_string(), e))?;

    sync_dir(dst.parent().unwrap_or(Path::new("/")))
}

/// Finishes or undoes a swap an earlier helper left half done (its intent
/// marker is still there): when every file has its new hash, the update is
/// complete and only the pending marker is written; otherwise every file
/// that has its new hash gets its `.prev` back. Returns what it did, and
/// restarts the services when it changed binaries.
pub(crate) fn recover_in(l: &Layout, host: &dyn UpdateHost) -> Option<&'static str> {
    let path = l.state.join(INTENT);
    let intent: Intent = serde_json::from_slice(&read_nofollow(&path, MAX_MARKER)?).ok()?;
    let current: Vec<Option<String>> = intent.files.iter().map(|f| hash_of(&f.path).ok().flatten()).collect();
    let done = intent.files.iter().zip(&current).all(|(f, c)| c.as_deref() == Some(f.new.as_str()));
    let what = if done {
        if read_marker(&l.state.join(PENDING)).is_none() {
            let p = Pending {
                from: intent.from.clone(),
                to: intent.to.clone(),
                started_ms: now_ms(),
                helper_starts: 0,
                agent_restarts_base: host.agent_restarts(),
            };

            if let Err(e) = save_pending(&p, &l.agent_dir, &l.state) {
                eprintln!("forge-agent-helper: self-update marker: {e}");
            }
        }

        "finished"
    } else {
        let mut restored = true;

        for (f, c) in intent.files.iter().zip(&current) {
            let _ = std::fs::remove_file(sibling(&f.path, ".new"));

            if c.as_deref() != Some(f.new.as_str()) {
                continue;
            }

            let back = prev(&f.path);

            let r = match &f.old {
                // The file did not exist before the update.
                None => std::fs::remove_file(&f.path),
                Some(_) if hash_of(&back).ok().flatten() == f.old => std::fs::rename(&back, &f.path),
                Some(_) => Err(std::io::Error::other("its .prev is not the file it replaced")),
            };

            if let Err(e) = r {
                eprintln!("forge-agent-helper: self-update: restoring {}: {e}", f.path.display());
                restored = false;
            }
        }

        if !restored {
            // Keep the record: the next start or update tries again.
            return Some("partly reverted");
        }

        "reverted"
    };

    let _ = std::fs::remove_file(&path);
    let _ = sync_dir(&l.state);
    eprintln!("forge-agent-helper: an interrupted self-update to {} was {what}", intent.to);
    let _ = host.restart();

    Some(what)
}

/// At helper start: finishes or undoes a swap a crash interrupted.
pub fn recover(agent_dir: &Path) -> Option<&'static str> {
    let l = Layout::system(agent_dir);
    let _lock = UpdateLock::acquire(&l.state).ok()?;

    recover_in(&l, &SystemHost)
}
