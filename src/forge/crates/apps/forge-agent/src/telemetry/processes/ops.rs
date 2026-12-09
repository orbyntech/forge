//! Process actions: signals, priorities, the parsed op and protected processes.

use serde::{Deserialize, Serialize};

use crate::error::{AgentError, AgentResult};

/// Signals the process view can send. Windows: `term` (End task, `taskkill`)
/// and `kill` (End process, `taskkill /F`) only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Signal {
    /// SIGTERM: ask the process to exit. Windows: `taskkill` asks it to close.
    Term,
    /// SIGKILL. Windows: `taskkill /F` (`TerminateProcess`).
    Kill,
    /// SIGHUP: many daemons reload their configuration.
    Hup,
    /// SIGINT: like Ctrl+C.
    Int,
}

impl Signal {
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "term" => Self::Term,
            "kill" => Self::Kill,
            "hup" => Self::Hup,
            "int" => Self::Int,
            _ => return None,
        })
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Term => "term",
            Self::Kill => "kill",
            Self::Hup => "hup",
            Self::Int => "int",
        }
    }
}

/// Windows priority classes Forge sets. Realtime is never offered: it can
/// starve the system's own threads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriorityClass {
    Idle,
    BelowNormal,
    Normal,
    AboveNormal,
    High,
}

impl PriorityClass {
    pub const ALL: [Self; 5] = [Self::Idle, Self::BelowNormal, Self::Normal, Self::AboveNormal, Self::High];

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.as_str() == s)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::BelowNormal => "below_normal",
            Self::Normal => "normal",
            Self::AboveNormal => "above_normal",
            Self::High => "high",
        }
    }

    /// The Win32 `*_PRIORITY_CLASS` value.
    #[must_use]
    pub const fn win32(self) -> u32 {
        match self {
            Self::Idle => 0x40,
            Self::BelowNormal => 0x4000,
            Self::Normal => 0x20,
            Self::AboveNormal => 0x8000,
            Self::High => 0x80,
        }
    }

    /// The class name of a Win32 value (`realtime` is reported, never set).
    #[must_use]
    pub fn name_of_win32(v: u32) -> Option<&'static str> {
        if v == 0x100 {
            return Some("realtime");
        }

        Self::ALL.into_iter().find(|c| c.win32() == v).map(Self::as_str)
    }
}

/// Lowest and highest nice value.
pub const NICE_RANGE: std::ops::RangeInclusive<i32> = -20..=19;

/// One process action, as the helper (Linux) or the agent (Windows) runs it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ProcessOp {
    /// Send `signal` to the process, and with `tree` then to its
    /// descendants, parents before children (as listed before acting).
    Signal {
        pid: u32,
        start_time: u64,
        signal: Signal,
        #[serde(default)]
        tree: bool,
    },
    /// Linux: set the nice value.
    Nice { pid: u32, start_time: u64, nice: i32 },
    /// Windows: set the priority class.
    PriorityClass { pid: u32, start_time: u64, class: PriorityClass },
}

impl ProcessOp {
    /// From the signed command's fields; validated.
    pub fn from_wire(a: &forge_proto::messages::ProcessAction) -> AgentResult<Self> {
        let op = match a.op.as_str() {
            "signal" => Self::Signal {
                pid: a.pid,
                start_time: a.start_time,
                signal: Signal::parse(&a.signal)
                    .ok_or_else(|| AgentError::invalid(format!("unknown signal `{}`", a.signal)))?,
                tree: a.tree,
            },
            "nice" => Self::Nice { pid: a.pid, start_time: a.start_time, nice: a.nice },
            "priority_class" => Self::PriorityClass {
                pid: a.pid,
                start_time: a.start_time,
                class: PriorityClass::parse(&a.class)
                    .ok_or_else(|| AgentError::invalid(format!("unknown priority class `{}`", a.class)))?,
            },
            other => return Err(AgentError::invalid(format!("unknown process action `{other}`"))),
        };

        op.validate()?;

        Ok(op)
    }

    #[must_use]
    pub const fn pid(&self) -> u32 {
        match self {
            Self::Signal { pid, .. } | Self::Nice { pid, .. } | Self::PriorityClass { pid, .. } => *pid,
        }
    }

    #[must_use]
    pub const fn start_time(&self) -> u64 {
        match self {
            Self::Signal { start_time, .. }
            | Self::Nice { start_time, .. }
            | Self::PriorityClass { start_time, .. } => *start_time,
        }
    }

    /// Checks the arguments and that this OS supports the action.
    pub fn validate(&self) -> AgentResult<()> {
        self.validate_for(cfg!(windows))
    }

    pub(super) fn validate_for(&self, windows: bool) -> AgentResult<()> {
        if self.pid() == 0 {
            return Err(AgentError::invalid("PID 0 is not a process Forge can act on"));
        }

        match self {
            Self::Signal { signal: s @ (Signal::Hup | Signal::Int), .. } if windows => Err(AgentError::unsupported(
                format!("Windows has no `{}` signal; use `term` (End task) or `kill` (End process)", s.as_str()),
            )),
            Self::Nice { nice, .. } if !NICE_RANGE.contains(nice) => {
                Err(AgentError::invalid(format!("nice must be -20 to 19, not {nice}")))
            }
            Self::Nice { .. } if windows => {
                Err(AgentError::unsupported("Windows uses priority classes, not nice values"))
            }
            Self::PriorityClass { .. } if !windows => {
                Err(AgentError::unsupported("priority classes are for Windows; use nice"))
            }
            _ => Ok(()),
        }
    }
}

/// Windows processes that keep the system running; ending one stops or
/// restarts Windows. Names compared case-insensitively, without `.exe`.
const WINDOWS_PROTECTED: [&str; 11] = [
    "system",
    "registry",
    "secure system",
    "memory compression",
    "smss",
    "csrss",
    "wininit",
    "services",
    "lsass",
    "lsaiso",
    "winlogon",
];

/// Why Forge refuses to act on this process, if it does: the kernel's and
/// init's processes, kernel threads, Windows system processes, and Forge's
/// own components (the agent, its helper, a co-located control plane),
/// which are managed through their services instead.
#[must_use]
pub fn protected_reason(pid: u32, ppid: Option<u32>, name: &str, windows: bool) -> Option<String> {
    let lower = name.trim().to_lowercase();
    let base = lower.strip_suffix(".exe").unwrap_or(&lower);

    if pid == 0 {
        return Some("PID 0 belongs to the kernel".into());
    }

    if base == "forge" || base.starts_with("forge-") || base.starts_with("forge_") {
        return Some(format!("`{name}` is part of Orbyn Forge; manage it through its service or the node installer"));
    }

    if windows {
        if pid == 4 || WINDOWS_PROTECTED.contains(&base) {
            return Some(format!("`{name}` is a Windows system process; ending or changing it stops Windows"));
        }
    } else {
        if pid == 1 {
            return Some("PID 1 is the init system".into());
        }

        if pid == 2 || ppid == Some(2) {
            return Some(format!("`{name}` is a kernel thread"));
        }
    }

    None
}
