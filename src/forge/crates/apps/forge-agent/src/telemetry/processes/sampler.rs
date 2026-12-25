//! The long-lived process sampler and the per-process fields it reads.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
#[cfg(unix)]
use std::time::{Duration, Instant};

use serde_json::Value;
use sysinfo::{CpuRefreshKind, MemoryRefreshKind, RefreshKind, System};

/// Longest command line returned (characters).
const MAX_CMD: usize = 300;

pub(super) struct Sampler {
    pub(super) sys: System,
    /// uid (as text) → user name (Unix; Windows resolves SIDs itself).
    #[cfg(unix)]
    pub(super) users: HashMap<String, String>,
    #[cfg(unix)]
    users_read: Option<Instant>,
}

pub(super) fn sampler() -> &'static Mutex<Sampler> {
    static S: OnceLock<Mutex<Sampler>> = OnceLock::new();
    S.get_or_init(|| {
        keep_no_files_open();
        Mutex::new(Sampler {
            sys: System::new_with_specifics(
                RefreshKind::nothing()
                    .with_cpu(CpuRefreshKind::nothing().with_cpu_usage())
                    .with_memory(MemoryRefreshKind::everything()),
            ),
            #[cfg(unix)]
            users: HashMap::new(),
            #[cfg(unix)]
            users_read: None,
        })
    })
}

/// Stops sysinfo from keeping `/proc/<pid>/stat` open for every process
/// between refreshes. By default it keeps up to half the process's file
/// limit open (over 1,000 handles on a busy host) to save one `open` per
/// process per refresh; the sampler refreshes once a minute, so reopening
/// costs a few milliseconds a minute. Linux only; elsewhere a no-op.
fn keep_no_files_open() {
    sysinfo::set_open_files_limit(0);
}

/// uid → name from `/etc/passwd` (re-read at most once a minute).
#[cfg(unix)]
pub(super) fn user_names(s: &mut Sampler) -> HashMap<String, String> {
    if s.users_read.is_none_or(|t| t.elapsed() > Duration::from_secs(60)) {
        s.users = std::fs::read_to_string("/etc/passwd")
            .unwrap_or_default()
            .lines()
            .filter_map(|l| {
                let mut f = l.split(':');
                let name = f.next()?;
                let uid = f.nth(1)?.to_owned();
                Some((uid, name.to_owned()))
            })
            .collect();
        s.users_read = Some(Instant::now());
    }

    s.users.clone()
}

/// The owner's name: a uid looked up in `/etc/passwd`, or on Windows a SID
/// resolved to `DOMAIN\user` (cached; the SID itself when it cannot be).
pub(super) fn owner(users: &HashMap<String, String>, uid: &sysinfo::Uid) -> String {
    #[cfg(windows)]
    {
        let _ = users;
        crate::telemetry::processes_windows::account_name(uid)
    }
    #[cfg(not(windows))]
    {
        let id = uid.to_string();
        users.get(&id).cloned().unwrap_or(id)
    }
}

/// htop's state letter. Windows has no such states (sysinfo reports every
/// process as running or unknown), so it gets none.
pub(super) fn state_letter(st: sysinfo::ProcessStatus) -> Value {
    use sysinfo::ProcessStatus as P;

    if cfg!(windows) {
        return Value::Null;
    }

    let l = match st {
        P::Run => "R",
        P::Sleep | P::Idle => "S",
        P::UninterruptibleDiskSleep => "D",
        P::Zombie => "Z",
        P::Stop | P::Tracing => "T",
        P::Dead => "X",
        _ => "?",
    };

    Value::from(l)
}

pub(super) fn cmd_line(p: &sysinfo::Process) -> String {
    let parts: Vec<String> = p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect();
    let mut c = if parts.is_empty() { p.name().to_string_lossy().into_owned() } else { parts.join(" ") };
    if c.chars().count() > MAX_CMD {
        c = c.chars().take(MAX_CMD).collect::<String>() + "…";
    }

    c
}

/// Linux: processes and threads on the node, from `/proc/loadavg`, which
/// costs one small read. `None` elsewhere, or when it cannot be read.
pub(super) fn task_count() -> Option<usize> {
    #[cfg(target_os = "linux")]
    {
        parse_task_count(&std::fs::read_to_string("/proc/loadavg").ok()?)
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// The total in the fourth field of `/proc/loadavg` (`running/total`).
#[cfg(any(target_os = "linux", test))]
pub(super) fn parse_task_count(loadavg: &str) -> Option<usize> {
    loadavg.split_whitespace().nth(3)?.split_once('/')?.1.parse().ok()
}

/// Linux: the nice value from `/proc/<pid>/stat` (field 19).
#[cfg(target_os = "linux")]
fn nice_of(pid: u32) -> Option<i64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_nice(&stat)
}

/// Field 19 of `/proc/<pid>/stat`; the command name (field 2) may contain
/// spaces and parentheses, so fields are counted after the last `)`.
#[cfg(any(target_os = "linux", test))]
pub(super) fn parse_nice(stat: &str) -> Option<i64> {
    let rest = &stat[stat.rfind(')')? + 1..];

    // `rest` starts at field 3 (state); field 19 is 16 further.
    rest.split_whitespace().nth(16)?.parse().ok()
}

/// Per-row priority: Linux `nice`. Windows reports none: reading a class
/// needs a process handle, and D-080 keeps the agent free of `unsafe`.
pub(super) fn add_priority(row: &mut Value, pid: u32) {
    #[cfg(target_os = "linux")]
    {
        row["nice"] = nice_of(pid).map_or(Value::Null, Value::from);
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = (row, pid);
    }
}
