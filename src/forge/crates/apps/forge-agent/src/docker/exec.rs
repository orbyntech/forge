//! Health-check execs: targets, the stuck-run memory, and ending a run inside its container.

use std::time::Duration;

use serde_json::{Value, json};

use crate::error::AgentResult;

use super::api;

/// How a command run in an app's container ended ([`exec_in_app`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecEnd {
    /// It ran to its end: exit code and the end of its output.
    Exited { code: i32, output: Vec<u8> },
    /// The timeout passed; the process was ended where that was possible.
    TimedOut,
    /// The container does not exist or is not running.
    NotRunning,
    /// A container of that name exists but does not carry Forge's label
    /// for the app: nothing was run in it.
    Foreign,
    /// An earlier run of the same check outlived its timeout and could not
    /// be ended: nothing new was started.
    StillRunning,
    /// Docker could not start the command (not found, not executable).
    StartFailed { detail: String },
}

/// Where a health check's command runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecTarget {
    /// `forge-app-<ns>-<app>`.
    pub container: String,
    /// The value of the container's `forge.app` label: `<ns>/<app>`.
    pub app_label: String,
    /// Names the check, so a run that could not be ended is not started again.
    pub check: String,
}

/// Bytes of a run's output returned (its end).
pub(super) const EXEC_TAIL: usize = 512;
pub(super) const EXEC_QUICK: Duration = Duration::from_secs(5);

/// Runs that outlived their timeout and could not be ended, by check: the
/// exec id and the container's full id. Owned by the helper's
/// [`crate::health::exec::Runner`].
#[derive(Debug, Default)]
pub struct StuckRuns(std::sync::Mutex<std::collections::HashMap<String, (String, String)>>);

impl StuckRuns {
    pub(super) fn get(&self, check: &str) -> Option<(String, String)> {
        self.0.lock().ok()?.get(check).cloned()
    }

    pub(super) fn forget(&self, check: &str) {
        if let Ok(mut s) = self.0.lock() {
            s.remove(check);
        }
    }

    pub(super) fn remember(&self, check: &str, exec: &str, container: &str) {
        if let Ok(mut s) = self.0.lock() {
            s.insert(check.to_owned(), (exec.to_owned(), container.to_owned()));
        }
    }
}

/// The Engine API body that creates the exec: the argv as given, no TTY, no
/// stdin, and no `User`, so it runs as the container's default user. Never
/// privileged, never with extra environment.
#[must_use]
pub fn exec_create_body(cmd: &[String]) -> Value {
    json!({ "AttachStdin": false, "AttachStdout": true, "AttachStderr": true, "Tty": false, "Cmd": cmd })
}

/// Whether Docker's inspect answer is the container Forge created for the
/// app `label` names (`<ns>/<app>`): the name alone cannot tell
/// `a-b`/`c` from `a`/`b-c`.
#[must_use]
pub fn is_app_container(inspect: &Value, label: &str) -> bool {
    inspect.pointer("/Config/Labels/forge.app").and_then(Value::as_str) == Some(label)
}

/// Whether `/proc/<pid>/cgroup` (`cgroups`) places a process in the
/// container with the full id `container`.
#[must_use]
pub fn in_container_cgroup(cgroups: &str, container: &str) -> bool {
    container.len() == 64
        && container.bytes().all(|b| b.is_ascii_hexdigit())
        && cgroups.lines().any(|l| l.contains(container))
}

/// Ends the exec'd process `pid` (as Docker reports it, in the host's
/// numbering) if it belongs to `container`. The process is pinned with a
/// pidfd before its cgroup is read, and signalled through that pidfd, so a
/// recycled pid is never hit: if the process ended in between, the signal
/// goes nowhere.
#[cfg(target_os = "linux")]
fn kill_in_container(pid: i64, container: &str) -> bool {
    use rustix::process::{Pid, PidfdFlags, Signal, pidfd_open, pidfd_send_signal};
    let Some(pid) = i32::try_from(pid).ok().filter(|p| *p > 1).and_then(Pid::from_raw) else { return false };
    let Ok(fd) = pidfd_open(pid, PidfdFlags::empty()) else { return false };

    // Unreadable (the process is gone): an empty text matches no container.
    let cgroups = std::fs::read_to_string(format!("/proc/{}/cgroup", pid.as_raw_nonzero())).unwrap_or_default();

    in_container_cgroup(&cgroups, container) && pidfd_send_signal(&fd, Signal::KILL).is_ok()
}

#[cfg(not(target_os = "linux"))]
fn kill_in_container(_pid: i64, _container: &str) -> bool {
    false
}

/// `Some(pid)` while the exec still runs.
async fn exec_running(exec: &str) -> AgentResult<Option<i64>> {
    // 404: Docker forgot the exec, so it does not run.
    let v = api("GET", &format!("/exec/{exec}/json"), None, EXEC_QUICK).await?.unwrap_or(Value::Null);

    // A missing pid is 0, which `kill_in_container` never signals.
    Ok((v["Running"].as_bool() == Some(true)).then(|| v["Pid"].as_i64().unwrap_or(0)))
}

/// Ends an exec that outlived its timeout. `true` when it no longer runs.
pub(super) async fn end_exec(exec: &str, container: &str) -> bool {
    for _ in 0..3 {
        match exec_running(exec).await {
            Ok(None) => return true,
            Ok(Some(pid)) => {
                kill_in_container(pid, container);
            }
            Err(_) => return false,
        }

        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    matches!(exec_running(exec).await, Ok(None))
}
