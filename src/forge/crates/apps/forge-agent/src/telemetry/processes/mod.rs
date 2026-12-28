//! `processes`: an htop-like snapshot of the node, on demand (`ProcessList`,
//! read-only, run by the agent), and process actions (`ProcessAction`,
//! D-080): end a process or a process tree, or change its priority.
//!
//! Per-process CPU is the use between two readings of the process's total
//! CPU time, in percent of one core (htop semantics). The live list and the
//! per-minute node history each keep their own last reading, and the first
//! live list measures for half a second before it answers (D-342).
//!
//! Actions run with the node's highest privilege: on Linux in the root
//! helper, which derives them from the signed command only (D-068); on
//! Windows in the agent itself (LocalSystem). Every action names the
//! process's start time, and the node refuses when the PID now belongs to
//! another process. Protected processes (init, kernel threads, Windows
//! system processes, Forge's own) are refused before anything is sent.

mod act;
mod ops;
mod placement;
#[cfg(target_os = "linux")]
mod platform_linux;
#[cfg(not(any(target_os = "linux", windows)))]
mod platform_other;
#[cfg(windows)]
mod platform_windows;
mod sampler;
mod snapshot;
mod usage;

pub use act::*;
pub use ops::*;
#[cfg(target_os = "linux")]
use platform_linux as platform;
#[cfg(not(any(target_os = "linux", windows)))]
use platform_other as platform;
#[cfg(windows)]
use platform_windows as platform;
pub use snapshot::*;

#[cfg(test)]
mod tests;
