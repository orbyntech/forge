//! What this host allows of a self-update.

#[cfg(target_os = "linux")]
use std::path::Path;
use std::path::PathBuf;

#[cfg(target_os = "linux")]
use super::*;

/// Folder of the installed binaries.
#[cfg(target_os = "linux")]
pub(crate) const BIN_DIR: &str = "/usr/local/bin";

/// What the helper sees on this host, for [`assess`]. Plain values, so the
/// assessment is tested without a host.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HostProbe {
    /// systemd runs as init (`/run/systemd/system`).
    pub systemd: bool,
    pub curl: bool,
    /// `/usr/local/bin` is writable and not on a read-only mount.
    pub bin_dir_writable: bool,
    /// Free bytes on the file system of `/usr/local/bin`.
    pub free_bytes: Option<u64>,
    /// Size of the installed agent and helper.
    pub binaries_bytes: u64,
    /// The binaries sit in a container's image layer (overlay root).
    pub image_layer: bool,
}

/// Whether this node can update its own agent, and why not.
#[must_use]
pub fn assess(p: &HostProbe) -> forge_proto::facts::SelfUpdateCapability {
    use forge_proto::facts::{SelfUpdateCapability, Supervisor, UpdateIssue};
    let mut reasons = Vec::new();

    if !p.systemd {
        reasons.push(UpdateIssue::NoSystemd);
    }

    if !p.curl {
        reasons.push(UpdateIssue::NoCurl);
    }

    if !p.bin_dir_writable {
        reasons.push(UpdateIssue::BinDirNotWritable);
    }

    // The swap writes `.new` copies next to the binaries and keeps `.prev`.
    if p.free_bytes.is_some_and(|free| free < p.binaries_bytes.saturating_mul(2)) {
        reasons.push(UpdateIssue::LowDisk);
    }

    let warnings = if p.image_layer { vec![UpdateIssue::EphemeralContainer] } else { Vec::new() };

    SelfUpdateCapability {
        supervisor: if p.systemd { Supervisor::Systemd } else { Supervisor::None },
        ready: reasons.is_empty(),
        reasons,
        warnings,
        helper_version: crate::VERSION.to_owned(),
    }
}

/// Whether `curl` is on `PATH` (or in the usual places).
pub(crate) fn curl_installed() -> bool {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::env::split_paths(&path)
        .chain(["/usr/bin", "/bin", "/usr/local/bin"].map(PathBuf::from))
        .any(|d| d.join("curl").is_file())
}

/// Looks at this host. Blocking (file system calls): run it in
/// `spawn_blocking`.
#[cfg(target_os = "linux")]
#[must_use]
pub fn probe_host() -> HostProbe {
    use rustix::fs::{Access, StatVfsMountFlags};
    let dir = Path::new(BIN_DIR);
    let vfs = rustix::fs::statvfs(dir).ok();
    let read_only = vfs.as_ref().is_some_and(|v| v.f_flag.contains(StatVfsMountFlags::RDONLY));
    let size = |p: &str| std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    let container = Path::new("/.dockerenv").exists() || Path::new("/run/.containerenv").exists();

    // OVERLAYFS_SUPER_MAGIC: the image layer of a container.
    // `f_type` has a different integer type per target.
    let overlay = rustix::fs::statfs(dir).is_ok_and(|f| u64::try_from(f.f_type).ok() == Some(0x794c_7630));

    HostProbe {
        systemd: Path::new("/run/systemd/system").exists(),
        curl: curl_installed(),
        bin_dir_writable: !read_only && rustix::fs::access(dir, Access::WRITE_OK).is_ok(),
        free_bytes: vfs.map(|v| v.f_bavail.saturating_mul(v.f_frsize)),
        binaries_bytes: size(AGENT_BIN) + size(HELPER_BIN) + size(DNS_BIN),
        image_layer: container && overlay,
    }
}

/// Elsewhere self-update is not available.
#[cfg(not(target_os = "linux"))]
#[must_use]
pub fn probe_host() -> HostProbe {
    HostProbe { curl: curl_installed(), ..HostProbe::default() }
}

/// This host's self-update capability (for the helper's `Capabilities`).
pub async fn capability() -> Option<forge_proto::facts::SelfUpdateCapability> {
    match tokio::task::spawn_blocking(probe_host).await {
        Ok(p) => Some(assess(&p)),
        Err(e) => {
            // Unknown is the honest answer: the server then treats the node
            // like an older agent and lets the node's own refusal decide.
            tracing::warn!(error = %e, "self-update capability probe failed");
            None
        }
    }
}
