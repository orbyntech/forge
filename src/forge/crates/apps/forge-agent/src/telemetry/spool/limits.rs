//! Spool limits and the free-disk probe.

use std::path::Path;

use forge_proto::messages::SpoolTuning;

use super::MIB;

/// Spool limits; [`Limits::from_tuning`] applies the node settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Most bytes of ready files plus the write buffer.
    pub max_bytes: u64,
    /// Nothing is written while the spool's disk has less free space.
    pub min_free_bytes: u64,
    /// Ready files older than this are dropped, milliseconds.
    pub max_age_ms: i64,
    /// The buffer is sealed at this many raw bytes.
    pub seal_bytes: u64,
    /// ... or this long after its first row, milliseconds.
    pub seal_ms: i64,
    /// zstd level, 1 to 3.
    pub level: i32,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: 512 * MIB,
            min_free_bytes: 256 * MIB,
            max_age_ms: 3 * 24 * 3_600_000,
            seal_bytes: 4 * MIB,
            seal_ms: 10_000,
            level: 1,
        }
    }
}

impl Limits {
    /// The defaults with the node settings applied (`0` keeps a default),
    /// clamped to safe ranges.
    #[must_use]
    pub fn from_tuning(t: &SpoolTuning) -> Self {
        let d = Self::default();
        let pick = |v: u64, def: u64| if v == 0 { def } else { v };
        let secs_ms = |s: u64| i64::try_from(s.saturating_mul(1_000)).unwrap_or(i64::MAX);

        Self {
            max_bytes: pick(t.max_bytes, d.max_bytes).clamp(16 * MIB, 64 * 1024 * MIB),
            min_free_bytes: if t.min_free_bytes == 0 { d.min_free_bytes } else { t.min_free_bytes },
            max_age_ms: if t.max_age_secs == 0 {
                d.max_age_ms
            } else {
                secs_ms(t.max_age_secs.clamp(600, 30 * 86_400))
            },
            seal_bytes: pick(t.seal_bytes, d.seal_bytes).clamp(64 * 1024, 16 * MIB),
            seal_ms: if t.seal_secs == 0 { d.seal_ms } else { secs_ms(t.seal_secs.clamp(1, 300)) },
            level: if t.zstd_level == 0 { d.level } else { i32::try_from(t.zstd_level.clamp(1, 3)).unwrap_or(1) },
        }
    }
}

/// Free space on the disk holding the spool.
pub trait FreeDisk: Send + Sync + std::fmt::Debug {
    /// Bytes available to this process; `None` when unknown (not refused).
    fn free(&self, dir: &Path) -> Option<u64>;
}

/// The operating system's view (statvfs; on Windows the volume holding the folder).
#[derive(Debug, Default)]
pub struct SystemFreeDisk;

impl FreeDisk for SystemFreeDisk {
    #[cfg(unix)]
    fn free(&self, dir: &Path) -> Option<u64> {
        let s = rustix::fs::statvfs(dir).ok()?;
        Some(s.f_bavail.saturating_mul(s.f_frsize))
    }

    #[cfg(not(unix))]
    fn free(&self, dir: &Path) -> Option<u64> {
        let disks = sysinfo::Disks::new_with_refreshed_list();
        disks
            .list()
            .iter()
            .filter(|d| dir.starts_with(d.mount_point()))
            .max_by_key(|d| d.mount_point().as_os_str().len())
            .map(sysinfo::Disk::available_space)
    }
}
