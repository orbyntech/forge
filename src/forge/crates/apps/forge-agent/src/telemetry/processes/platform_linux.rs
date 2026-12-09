//! Linux: pidfd-based signals (a reused PID can never receive them) and
//! `setpriority`, through rustix.

use rustix::io::Errno;
use rustix::process::{Pid, PidfdFlags, Signal as Sig};

use super::Signal;
use crate::telemetry::error::{TelemetryError, TelemetryResult};

fn start_time_now(pid: u32) -> Option<u64> {
    let mut sys = sysinfo::System::new();
    let p = sysinfo::Pid::from_u32(pid);
    sys.refresh_processes_specifics(
        sysinfo::ProcessesToUpdate::Some(&[p]),
        true,
        sysinfo::ProcessRefreshKind::nothing(),
    );

    sys.process(p).map(sysinfo::Process::start_time)
}

fn rpid(pid: u32) -> TelemetryResult<Pid> {
    i32::try_from(pid).ok().and_then(Pid::from_raw).ok_or(TelemetryError::BadPid { pid })
}

/// `Ok(false)` when the process is gone.
pub(super) fn signal(pid: u32, started: u64, signal: Signal) -> TelemetryResult<bool> {
    let p = rpid(pid)?;

    let sig = match signal {
        Signal::Term => Sig::TERM,
        Signal::Kill => Sig::KILL,
        Signal::Hup => Sig::HUP,
        Signal::Int => Sig::INT,
    };

    // Pin the process first, then check it is the one listed: a PID
    // reused after this point cannot receive the signal.
    let fd = match rustix::process::pidfd_open(p, PidfdFlags::empty()) {
        Ok(fd) => Some(fd),
        Err(Errno::SRCH) => return Ok(false),
        Err(_) => None, // kernel before 5.3: plain kill(2) below
    };

    match start_time_now(pid) {
        None => return Ok(false),
        Some(t) if t != started => return Err(super::stale_message(pid)),
        Some(_) => {}
    }

    let r = match &fd {
        Some(fd) => rustix::process::pidfd_send_signal(fd, sig),
        None => rustix::process::kill_process(p, sig),
    };

    match r {
        Ok(()) => Ok(true),
        Err(Errno::SRCH) => Ok(false),
        Err(errno) => Err(TelemetryError::SignalFailed { pid, errno }),
    }
}

pub(super) fn nice(pid: u32, started: u64, nice: i32) -> TelemetryResult<bool> {
    let p = rpid(pid)?;

    match start_time_now(pid) {
        None => return Ok(false),
        Some(t) if t != started => return Err(super::stale_message(pid)),
        Some(_) => {}
    }

    match rustix::process::setpriority_process(Some(p), nice) {
        Ok(()) => Ok(true),
        Err(Errno::SRCH) => Ok(false),
        Err(errno) => Err(TelemetryError::NiceFailed { pid, errno }),
    }
}

pub(super) fn priority_class(_: u32, _: u64, _: super::PriorityClass) -> TelemetryResult<bool> {
    Err(TelemetryError::ClassOffWindows)
}
