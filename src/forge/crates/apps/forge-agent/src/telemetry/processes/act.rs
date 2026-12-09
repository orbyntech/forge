//! Running a process action against a process or a process tree.

use std::collections::HashMap;

use serde_json::{Value, json};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use super::{ProcessOp, platform, protected_reason};
use crate::error::AgentResult;
use crate::telemetry::error::{TelemetryError, TelemetryResult};

/// The processes an action touches: the target first and, for a tree, its
/// descendants, parents before children. Each with its start time.
///
/// The target goes first: a parent that waits for its children (a shell,
/// a supervisor) would otherwise exit or restart them when they end. The
/// descendants are listed before anything is sent, so ones reparented to
/// init once their parent ends are still reached, by PID and start time.
pub(super) fn targets(sys: &System, pid: u32, tree: bool) -> Vec<(u32, u64)> {
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();

    for (p, proc_) in sys.processes() {
        if proc_.thread_kind().is_some() {
            continue;
        }

        if let Some(parent) = proc_.parent() {
            children.entry(parent.as_u32()).or_default().push(p.as_u32());
        }
    }

    let mut order = vec![pid];

    if tree {
        // Breadth-first: each process before its children.
        let mut i = 0;

        while i < order.len() && order.len() < 10_000 {
            if let Some(kids) = children.get(&order[i]) {
                order.extend(kids.iter().copied().filter(|k| *k != pid));
            }

            i += 1;
        }
    }

    order.into_iter().filter_map(|p| sys.process(sysinfo::Pid::from_u32(p)).map(|x| (p, x.start_time()))).collect()
}

/// Runs a process action on this node. Refuses before acting when the PID
/// was reused or any affected process is protected.
pub fn run(op: &ProcessOp) -> AgentResult<Value> {
    Ok(act(op)?)
}

fn act(op: &ProcessOp) -> TelemetryResult<Value> {
    op.validate()?;
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let pid = op.pid();
    let target = sys.process(sysinfo::Pid::from_u32(pid)).ok_or(TelemetryError::NotRunning { pid })?;

    if target.start_time() != op.start_time() {
        return Err(stale_message(pid));
    }

    let tree = matches!(op, ProcessOp::Signal { tree: true, .. });
    let list = targets(&sys, pid, tree);

    for (p, _) in &list {
        if let Some(x) = sys.process(sysinfo::Pid::from_u32(*p))
            && let Some(why) =
                protected_reason(*p, x.parent().map(sysinfo::Pid::as_u32), &x.name().to_string_lossy(), cfg!(windows))
        {
            return Err(if *p == pid {
                TelemetryError::Protected { why }
            } else {
                TelemetryError::TreeProtected { pid: *p, why }
            });
        }
    }

    let (mut done, mut gone) = (Vec::new(), Vec::new());

    for (p, started) in list {
        let r = match op {
            ProcessOp::Signal { signal, .. } => platform::signal(p, started, *signal),
            ProcessOp::Nice { nice, .. } => platform::nice(p, started, *nice),
            ProcessOp::PriorityClass { class, .. } => platform::priority_class(p, started, *class),
        };

        match r {
            Ok(true) => done.push(p),
            // Exited meanwhile: nothing left to do. Only an error for the target.
            Ok(false) if p == pid => {
                return Err(TelemetryError::ExitedBefore { pid });
            }
            Ok(false) => gone.push(p),
            // A descendant that exited and whose PID was taken since the
            // listing is not part of the tree any more.
            Err(TelemetryError::Stale(_)) if p != pid => gone.push(p),
            Err(e) if p == pid || done.is_empty() => return Err(e),
            Err(e) => return Err(TelemetryError::PartlyDone { source: Box::new(e), done }),
        }
    }

    Ok(json!({ "pid": pid, "action": op, "affected": done, "exited": gone }))
}

/// The PID `pid` was reused since the list was read.
pub(crate) const fn stale_message(pid: u32) -> TelemetryError {
    TelemetryError::Stale(pid)
}
