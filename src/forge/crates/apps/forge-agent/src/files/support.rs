//! Shared helpers: stale partial uploads, ids, path locks, trash metadata, entries and budgets.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use forge_core::files::{EntryKind, FileEntry, FilePath, RootSpec, UPLOAD_PREFIX};
use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};

use super::{Fs, Kind, MAX_COPY_BYTES, MAX_COPY_ENTRIES, Meta, now_ms};

/// A partial upload file not written for this long is abandoned: upload
/// sessions expire 24 hours after they start (`forge_files::UPLOAD_TTL_MS`),
/// so no resumable upload can still need it.
pub(crate) const STALE_PART_MS: i64 = 24 * 60 * 60 * 1000;

/// Removes abandoned partial uploads (`.forge-upload-*.part` regular files
/// older than [`STALE_PART_MS`]) in `dir`. Best effort; folders with that
/// prefix (extractions in progress) and anything else are left alone.
pub(crate) fn sweep_stale_parts<F: Fs>(fs: &F, dir: &[String]) {
    let Ok((names, _, _)) = fs.read_dir(dir) else { return };
    let cutoff = now_ms() - STALE_PART_MS;

    for n in names.into_iter().filter(|n| n.starts_with(UPLOAD_PREFIX) && n.ends_with(".part")) {
        let p = with(dir, n);
        if let Ok(m) = fs.stat(&p)
            && m.kind == Kind::File
            && m.modified_ms < cutoff
        {
            let _ = fs.remove_file(&p);
        }
    }
}

pub(crate) fn b64() -> base64::engine::GeneralPurpose {
    base64::engine::general_purpose::STANDARD
}

pub(super) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

pub(crate) fn random_id() -> String {
    use ring::rand::SecureRandom as _;
    let mut b = [0u8; 12];
    let _ = ring::rand::SystemRandom::new().fill(&mut b);

    hex(&b)
}

/// One writer at a time per destination (commits, renames, copies).
pub(super) struct PathLock(String);

impl PathLock {
    pub(super) fn set() -> &'static Mutex<HashSet<String>> {
        static LOCKS: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
        LOCKS.get_or_init(|| Mutex::new(HashSet::new()))
    }

    pub(super) fn take(key: String) -> AgentResult<Self> {
        let mut set = Self::set().lock().map_err(|_| AgentError::failed("lock poisoned"))?;
        if !set.insert(key.clone()) {
            return Err(AgentError::busy("another change to this path is in progress; try again"));
        }

        Ok(Self(key))
    }
}

impl Drop for PathLock {
    fn drop(&mut self) {
        if let Ok(mut set) = Self::set().lock() {
            set.remove(&self.0);
        }
    }
}

/// What a trash entry remembers.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct TrashMeta {
    pub(super) root: RootSpec,
    pub(super) path: FilePath,
    pub(super) deleted_at: i64,
    pub(super) size: u64,
    pub(super) kind: EntryKind,
}

/// uid/gid → name from `/etc/passwd` and `/etc/group` (empty on Windows).
pub(crate) struct Ids {
    pub(crate) users: std::collections::HashMap<u32, String>,
    pub(crate) groups: std::collections::HashMap<u32, String>,
}

impl Ids {
    /// Names, re-read at most once a minute.
    pub(crate) fn get() -> std::sync::Arc<Ids> {
        static IDS: Mutex<Option<(std::time::Instant, std::sync::Arc<Ids>)>> = Mutex::new(None);
        let mut cached = IDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some((at, ids)) = cached.as_ref()
            && at.elapsed() < std::time::Duration::from_secs(60)
        {
            return ids.clone();
        }

        let ids = std::sync::Arc::new(Self::load());
        *cached = Some((std::time::Instant::now(), ids.clone()));

        ids
    }

    pub(super) fn load() -> Ids {
        {
            let parse = |file: &str| {
                std::fs::read_to_string(file)
                    .unwrap_or_default()
                    .lines()
                    .filter_map(|l| {
                        let mut f = l.split(':');
                        let name = f.next()?;
                        let id = f.nth(1)?.parse().ok()?;
                        Some((id, name.to_owned()))
                    })
                    .collect()
            };
            Ids { users: parse("/etc/passwd"), groups: parse("/etc/group") }
        }
    }
}

pub(super) fn entry(name: &str, m: &Meta) -> FileEntry {
    let ids = Ids::get();
    FileEntry {
        name: name.to_owned(),
        kind: m.kind.into(),
        size: if m.kind == Kind::File { m.size } else { 0 },
        modified_ms: m.modified_ms,
        mode: m.mode.map(|x| x & 0o7777),
        owner: m.uid.map(|u| ids.users.get(&u).cloned().unwrap_or_else(|| u.to_string())),
        group: m.gid.map(|g| ids.groups.get(&g).cloned().unwrap_or_else(|| g.to_string())),
        link_target: m.link_target.clone(),
        mount: false,
        protected: false,
        readonly: m.readonly,
        hidden: m.hidden,
    }
}

pub(crate) fn c(p: &FilePath) -> &[String] {
    p.components()
}

pub(crate) fn with(p: &[String], name: impl Into<String>) -> Vec<String> {
    let mut v = p.to_vec();
    v.push(name.into());

    v
}

/// Copy limits.
pub(super) struct Budget {
    pub(super) bytes: u64,
    pub(super) entries: usize,
}

impl Budget {
    pub(super) fn new() -> Self {
        Self { bytes: 0, entries: 0 }
    }

    pub(super) fn take(&mut self, m: &Meta) -> AgentResult<()> {
        self.entries += 1;

        if m.kind == Kind::File {
            self.bytes = self.bytes.saturating_add(m.size);
        }

        if self.entries > MAX_COPY_ENTRIES || self.bytes > MAX_COPY_BYTES {
            return Err(AgentError::failed("too large to copy at once (limit: 10,000 entries or 1 GiB)"));
        }

        Ok(())
    }
}
