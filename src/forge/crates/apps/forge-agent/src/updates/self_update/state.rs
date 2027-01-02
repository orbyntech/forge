//! Installed paths, update specs and the private files the helper keeps.

use std::path::{Path, PathBuf};
use std::time::Duration;

pub(crate) use crate::telemetry::node_analytics::now_ms;
use serde::{Deserialize, Serialize};

use crate::error::AgentResult;
use crate::updates::error::{UpdatesError, UpdatesResult};

/// Installed binaries.
pub const AGENT_BIN: &str = "/usr/local/bin/forge-agent";
pub const HELPER_BIN: &str = "/usr/local/bin/forge-agent-helper";
/// Cluster DNS (D-173); not on every node.
pub const DNS_BIN: &str = "/usr/local/bin/forge-dns";
/// The new agent must confirm within this time.
pub const CONFIRM_WITHIN: Duration = Duration::from_secs(300);
/// Helper starts allowed with the marker present before rolling back.
pub const MAX_STARTS: u32 = 3;
/// How often the watchdog looks at the agent's restart counter.
pub(crate) const WATCH_EVERY: Duration = Duration::from_secs(5);
/// Largest binary accepted (bytes).
pub(crate) const MAX_BYTES: u64 = 200 * 1024 * 1024;
/// How long a staged binary may take to print its version.
pub(crate) const DRY_RUN_LIMIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UpdateSpec {
    pub version: String,
    pub download_base: String,
    pub arch: String,
    pub agent_sha256: String,
    pub helper_sha256: String,
    /// Install even when `version` is older than this helper's.
    #[serde(default)]
    pub allow_downgrade: bool,
    /// The forge-dns on offer; `None` from a control plane without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dns_sha256: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Pending {
    pub from: String,
    pub to: String,
    pub started_ms: i64,
    #[serde(default)]
    pub helper_starts: u32,
    /// systemd's restart counter of the agent unit when the update started
    /// (lowered when the counter restarts from zero). Absent until first read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub agent_restarts_base: Option<u32>,
}

/// Root-only state of the helper (staging, authoritative markers).
pub const HELPER_STATE: &str = "/var/lib/forge-agent-helper";
pub(crate) const PENDING: &str = "update-pending.json";
/// Largest marker read (bytes).
pub(crate) const MAX_MARKER: u64 = 64 * 1024;

/// The agent's copy of the pending marker, in its state directory. The agent
/// only checks that it exists; the helper keeps the real one in [`HELPER_STATE`].
#[must_use]
pub fn marker(agent_dir: &Path) -> PathBuf {
    agent_dir.join(PENDING)
}

/// Creates `dir` (0700) if needed and checks that it is a real directory
/// owned by this (root) process, not a link someone planted.
pub(crate) fn ensure_private_dir(dir: &Path) -> AgentResult<()> {
    match std::fs::create_dir(dir) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(UpdatesError::file(dir, e).into()),
    }

    let meta = std::fs::symlink_metadata(dir).map_err(|e| UpdatesError::file(dir, e))?;
    if !meta.is_dir() {
        return Err(UpdatesError::NotADirectory { dir: dir.display().to_string() }.into());
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        if meta.uid() != rustix::process::geteuid().as_raw() {
            return Err(UpdatesError::NotOwnedByRoot { dir: dir.display().to_string() }.into());
        }
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))
            .map_err(|e| UpdatesError::file(dir, e))?;
    }
    Ok(())
}

/// A temporary name next to `path` that no other writer uses: the file
/// name, the process id and 64 random bits.
pub(crate) fn unique_tmp(path: &Path) -> UpdatesResult<PathBuf> {
    use ring::rand::SecureRandom as _;
    let mut r = [0u8; 8];
    ring::rand::SystemRandom::new().fill(&mut r).map_err(|_| UpdatesError::NoRandomness)?;
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let suffix: String = r.iter().map(|b| format!("{b:02x}")).collect();

    Ok(path.with_file_name(format!(".{name}.{}.{suffix}.tmp", std::process::id())))
}

/// Writes `path` through a fresh temporary file and a rename: a link at
/// `path` or at the temporary name is replaced or refused, never followed.
/// The temporary name is unique, so concurrent writers never share it;
/// the last rename wins (callers that load, modify and save hold a lock).
pub(crate) fn write_nofollow(path: &Path, data: &[u8]) -> AgentResult<()> {
    use std::io::Write as _;
    let tmp = unique_tmp(path)?;
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);

    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o644).custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0));
    }
    let mut f = opts.open(&tmp).map_err(|e| UpdatesError::file(&tmp, e))?;

    // The creation mode is masked by the umask (the installer runs with a
    // strict one), so set 0644 explicitly: the pin file must stay readable
    // by the unprivileged agent user.
    #[cfg(unix)]
    let made_readable = {
        use std::os::unix::fs::PermissionsExt;
        f.set_permissions(std::fs::Permissions::from_mode(0o644))
    };
    #[cfg(not(unix))]
    let made_readable = Ok(());
    let written = made_readable
        .and_then(|()| f.write_all(data))
        .and_then(|()| f.sync_all())
        .map_err(|e| UpdatesError::file(&tmp, e));
    drop(f);
    let renamed = written.and_then(|()| std::fs::rename(&tmp, path).map_err(|e| UpdatesError::file(path, e)));

    if renamed.is_err() {
        // Best effort: a failed write leaves no temporary file behind.
        let _ = std::fs::remove_file(&tmp);
    }

    Ok(renamed?)
}

/// Reads up to `max` bytes of `path` without following a link at it.
pub(crate) fn read_nofollow(path: &Path, max: u64) -> Option<Vec<u8>> {
    use std::io::Read as _;
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0));
    }
    let mut raw = Vec::new();
    opts.open(path).ok()?.take(max).read_to_end(&mut raw).ok()?;

    Some(raw)
}

/// SHA-256 (lower-case hex) and length of `path`, read in 64 KiB chunks
/// without following a link at it, so memory stays flat whatever the size.
/// Fails with `FileTooLarge` past `max` bytes. Blocking: call it from
/// `spawn_blocking` in async code.
pub(crate) fn sha256_nofollow(path: &Path, max: u64) -> std::io::Result<(String, u64)> {
    use std::io::Read as _;
    let mut opts = std::fs::OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(i32::try_from(rustix::fs::OFlags::NOFOLLOW.bits()).unwrap_or(0));
    }
    let mut f = opts.open(path)?;
    let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0u8; 64 * 1024];
    let mut total = 0u64;

    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }

        total += n as u64;

        if total > max {
            return Err(std::io::Error::new(std::io::ErrorKind::FileTooLarge, format!("larger than {max} bytes")));
        }

        ctx.update(&buf[..n]);
    }

    Ok((hex::encode(ctx.finish()), total))
}

/// Reads a marker without following a link at its path.
pub(crate) fn read_marker(path: &Path) -> Option<Pending> {
    serde_json::from_slice(&read_nofollow(path, MAX_MARKER)?).ok()
}

/// Records the pending update: the real marker in `state`, the agent's copy in `agent_dir`.
pub(crate) fn save_pending(p: &Pending, agent_dir: &Path, state: &Path) -> UpdatesResult<()> {
    let raw = serde_json::to_vec(p)?;
    write_nofollow(&state.join(PENDING), &raw)?;

    Ok(write_nofollow(&marker(agent_dir), &raw)?)
}

pub(crate) fn prev(p: &Path) -> PathBuf {
    sibling(p, ".prev")
}

/// `<path><suffix>` in the same folder.
pub(crate) fn sibling(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);

    PathBuf::from(s)
}
