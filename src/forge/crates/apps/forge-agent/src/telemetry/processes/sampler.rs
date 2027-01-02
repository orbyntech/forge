//! The long-lived process sampler and the per-process fields it reads.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use sysinfo::{
    CpuRefreshKind, MemoryRefreshKind, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind,
};

use super::usage::{Reading, Usage};

/// Longest command line returned (characters).
const MAX_CMD: usize = 300;
/// A live list asked for this soon after the last one (a second viewer, or
/// another sort order) shows the same reading: over a shorter time the
/// figures would mostly be rounding.
const REUSE: Duration = Duration::from_millis(500);
/// After this long the last reading says nothing about now.
const STALE: Duration = Duration::from_secs(15);
/// How long the first live list measures before it answers.
const FIRST_WINDOW: Duration = Duration::from_millis(500);

pub(super) struct Sampler {
    /// Processes and memory.
    pub(super) sys: System,
    /// The CPU totals of the live list only, so they cover the same time as
    /// its processes.
    pub(super) cpu: System,
    /// CPU use for the live list.
    pub(super) live: Usage,
    /// CPU use for the per-minute node history.
    pub(super) minute: Usage,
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
            cpu: System::new_with_specifics(
                RefreshKind::nothing().with_cpu(CpuRefreshKind::nothing().with_cpu_usage()),
            ),
            live: Usage::default(),
            minute: Usage::default(),
            #[cfg(unix)]
            users: HashMap::new(),
            #[cfg(unix)]
            users_read: None,
        })
    })
}

fn now() -> Instant {
    Instant::now()
}

/// What a refresh reads of each process. Threads are left out: a busy node
/// has many times more of them than processes, and no list shows them.
fn refresh_kind() -> ProcessRefreshKind {
    ProcessRefreshKind::nothing()
        .without_tasks()
        .with_cpu()
        .with_memory()
        .with_user(UpdateKind::OnlyIfNotSet)
        .with_cmd(UpdateKind::OnlyIfNotSet)
}

impl Sampler {
    /// Reads the processes for the live list. The first one after a pause
    /// takes two readings [`FIRST_WINDOW`] apart, so it has figures too.
    pub(super) fn read_live(&mut self) {
        match self.live.age(now()) {
            Some(age) if age < REUSE => return,
            Some(age) if age <= STALE => {}
            _ => {
                self.live_reading();
                std::thread::sleep(FIRST_WINDOW);
            }
        }

        self.live_reading();
    }

    fn live_reading(&mut self) {
        self.sys.refresh_memory();
        self.cpu.refresh_cpu_usage();
        let at = self.refresh();
        self.live.read(at, max_percent(&self.cpu), readings(&self.sys));
    }

    /// Reads the processes for the node history.
    pub(super) fn read_minute(&mut self) {
        let at = self.refresh();
        self.minute.read(at, max_percent(&self.cpu), readings(&self.sys));
    }

    fn refresh(&mut self) -> Instant {
        let at = now();
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());

        at
    }
}

/// The number of cores, at least 1.
pub(super) fn cores(cpu: &System) -> u16 {
    u16::try_from(cpu.cpus().len()).unwrap_or(u16::MAX).max(1)
}

/// The most CPU a process can use, in percent of one core.
fn max_percent(cpu: &System) -> f32 {
    f32::from(cores(cpu)) * 100.0
}

fn readings(sys: &System) -> impl Iterator<Item = Reading> + '_ {
    sys.processes().iter().map(|(pid, p)| Reading {
        pid: pid.as_u32(),
        started: p.start_time(),
        cpu_ms: p.accumulated_cpu_time(),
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
        s.users_read = Some(now());
    }

    s.users.clone()
}

/// The owner's name: a uid looked up in `/etc/passwd`, or on Windows a SID
/// resolved to `DOMAIN\user` (cached; the SID itself when it cannot be).
///
/// A container has its own accounts: its uid 999 is not the node's. So a
/// process in one gets the number, except for `root`, which is 0 everywhere.
pub(super) fn owner(users: &HashMap<String, String>, uid: &sysinfo::Uid, in_container: bool) -> String {
    #[cfg(windows)]
    {
        let _ = (users, in_container);
        crate::telemetry::processes_windows::account_name(uid)
    }
    #[cfg(not(windows))]
    {
        let id = uid.to_string();

        if in_container && id != "0" {
            return id;
        }

        users.get(&id).cloned().unwrap_or(id)
    }
}

/// htop's state letter. Windows has no such states (sysinfo reports every
/// process as running or unknown), so it gets none.
pub(super) fn state_letter(st: sysinfo::ProcessStatus) -> Option<&'static str> {
    use sysinfo::ProcessStatus as P;

    if cfg!(windows) {
        return None;
    }

    Some(match st {
        P::Run => "R",
        P::Sleep | P::Idle => "S",
        P::UninterruptibleDiskSleep => "D",
        P::Zombie => "Z",
        P::Stop | P::Tracing => "T",
        P::Dead => "X",
        _ => "?",
    })
}

/// Longest name Linux keeps for a process (`/proc/<pid>/comm`).
const COMM_MAX: usize = 15;

/// The process's name. Linux cuts it at 15 characters: the full one is taken
/// from the command line when that starts with the program.
pub(super) fn full_name(p: &sysinfo::Process) -> String {
    let name = p.name().to_string_lossy().into_owned();
    let program = p.cmd().first().map(|a| a.to_string_lossy());

    program.and_then(|a| uncut(&name, &a)).unwrap_or(name)
}

/// The file name of `program` when `name` is its first 15 characters.
pub(super) fn uncut(name: &str, program: &str) -> Option<String> {
    let file = program.rsplit('/').next()?;

    (name.len() == COMM_MAX && file.len() <= 64 && file.starts_with(name)).then(|| file.to_owned())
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

/// Linux: the nice value from `/proc/<pid>/stat` (field 19). Windows has a
/// priority class instead, and reading one needs a process handle: D-080
/// keeps the agent free of `unsafe`.
#[cfg(target_os = "linux")]
pub(super) fn nice_of(pid: u32) -> Option<i64> {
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
