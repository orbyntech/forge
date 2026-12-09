//! Confined command checks on Linux.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use forge_catalog::apps::Runtime;
use forge_catalog::health::Check;
use forge_core::{Clock, SystemClock};
use serde::{Deserialize, Serialize};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{OwnedSemaphorePermit, Semaphore};

use super::{
    CheckRef, ExecResult, MAX_PER_APP, MAX_RUNNING, QUEUE_WAIT, Refusal, container_command, exited, lookup,
    native_command, sanitize,
};

/// Largest command the worker reads (64 arguments of 4096 bytes, or a
/// 16 KiB script).
pub(crate) const MAX_JOB: usize = 512 * 1024;
/// Largest answer the helper reads from a worker.
pub(crate) const MAX_ANSWER: usize = 16 * 1024;
/// The shortest time between two starts of one check: a policy's
/// shortest period. The agent keeps the period; this holds for anyone
/// else who can reach the helper's socket.
pub(crate) const MIN_INTERVAL: Duration = Duration::from_millis(900);
/// Bytes of a run's output kept (its end); the rest is read and dropped.
pub(crate) const TAIL: usize = 512;
/// What a command finds on its `PATH`.
pub(crate) const PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin";
/// Readable and executable for a command, besides the app's folder.
pub(crate) const SYSTEM: &[&str] =
    &["/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/etc", "/opt", "/proc", "/sys"];
/// Devices a command may read.
pub(crate) const DEVICES: &[&str] = &["/dev/zero", "/dev/random", "/dev/urandom"];
/// The least Landlock ABI a command check runs under: the first that
/// controls truncation, so a check can neither write nor empty a file.
pub(crate) const MIN_LANDLOCK_ABI: u8 = 3;
/// The cgroup v2 mount and the group that holds one cgroup per run.
pub(crate) const CGROUP_ROOT: &str = "/sys/fs/cgroup";
pub(crate) const CGROUP_PARENT: &str = "forge-health";
/// Processes and threads one run may have at once (worker included).
pub(crate) const PIDS_MAX: u32 = 64;
/// Memory one run may use.
pub(crate) const MEMORY_MAX: u64 = 256 * 1024 * 1024;

mod cage;
mod checks;
mod runner;
mod worker;

#[cfg(test)]
mod tests;

pub(crate) use cage::*;
pub(crate) use checks::*;
pub use runner::*;
pub use worker::*;
