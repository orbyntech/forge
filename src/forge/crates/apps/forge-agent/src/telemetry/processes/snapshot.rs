//! The process list (`ProcessList`) and the top processes of a heartbeat.

#[cfg(not(unix))]
use std::collections::HashMap;

use serde_json::{Value, json};
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use super::PriorityClass;
use super::sampler::*;

/// Most processes returned.
pub const MAX_LIMIT: u32 = 500;

/// What this node can do to a process, so the console offers only that.
#[must_use]
pub fn capabilities() -> Value {
    if cfg!(windows) {
        json!({
            "signals": ["term", "kill"],
            "tree": true,
            "nice": false,
            "priority_classes": PriorityClass::ALL.iter().map(|c| c.as_str()).collect::<Vec<_>>(),
        })
    } else {
        json!({ "signals": ["term", "kill", "hup", "int"], "tree": true, "nice": true, "priority_classes": [] })
    }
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

/// The `n` processes using the most CPU and the `n` using the most memory
/// (their union), for the per-minute node history. Kernel threads are skipped.
#[must_use]
pub fn top(n: usize) -> Vec<forge_proto::messages::TopProcess> {
    let Ok(mut s) = sampler().lock() else { return Vec::new() };
    s.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
    #[cfg(unix)]
    let users = user_names(&mut s);
    #[cfg(not(unix))]
    let users: HashMap<String, String> = HashMap::new();
    let all: Vec<(&sysinfo::Pid, &sysinfo::Process)> =
        s.sys.processes().iter().filter(|(_, p)| p.thread_kind().is_none()).collect();
    let mut by_cpu: Vec<usize> = (0..all.len()).collect();
    by_cpu.sort_by(|a, b| all[*b].1.cpu_usage().total_cmp(&all[*a].1.cpu_usage()));
    let mut by_mem: Vec<usize> = (0..all.len()).collect();
    by_mem.sort_by_key(|i| std::cmp::Reverse(all[*i].1.memory()));
    let mut picked: Vec<usize> = by_cpu.into_iter().take(n).collect();

    for i in by_mem.into_iter().take(n) {
        if !picked.contains(&i) {
            picked.push(i);
        }
    }

    picked
        .into_iter()
        .map(|i| {
            let (pid, p) = all[i];
            let mut cmd = cmd_line(p);
            if cmd.len() > 256 {
                let mut cut = 256;

                while !cmd.is_char_boundary(cut) {
                    cut -= 1;
                }

                cmd.truncate(cut);
            }

            forge_proto::messages::TopProcess {
                pid: pid.as_u32(),
                name: p.name().to_string_lossy().into_owned(),
                user: p.user_id().map(|u| owner(&users, u)).unwrap_or_default(),
                cpu_percent: p.cpu_usage(),
                mem_bytes: p.memory(),
                cmd,
            }
        })
        .collect()
}

/// Snapshot: a summary header (per-core CPU, memory, swap, load, tasks,
/// uptime) and up to `limit` processes sorted by `sort`
/// (`cpu` | `mem` | `pid` | `time` | `name`), optionally filtered by a
/// case-insensitive substring of the name, command line or user.
#[must_use]
pub fn snapshot(sort: &str, limit: u32, filter: &str) -> Value {
    let Ok(mut s) = sampler().lock() else { return json!({ "error": "sampler unavailable" }) };
    s.sys.refresh_cpu_usage();
    s.sys.refresh_memory();
    s.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, refresh_kind());
    let mem_total = s.sys.total_memory();
    let cpus: Vec<f32> = s.sys.cpus().iter().map(sysinfo::Cpu::cpu_usage).collect();
    let cpu_total = s.sys.global_cpu_usage();
    let (mem_used, swap_total, swap_used) = (s.sys.used_memory(), s.sys.total_swap(), s.sys.used_swap());

    // Windows has no load average (sysinfo reports zeros): none, not 0.00.
    let load = if cfg!(windows) {
        Value::Null
    } else {
        let l = System::load_average();
        json!([l.one, l.five, l.fifteen])
    };

    #[cfg(unix)]
    let users = user_names(&mut s);
    #[cfg(not(unix))]
    let users: HashMap<String, String> = HashMap::new();
    let needle = filter.trim().to_lowercase();

    let mut running = 0u32;
    let mut rows: Vec<(f32, u64, u32, u64, String, Value)> = Vec::new();
    let all = s.sys.processes();

    for (pid, p) in all {
        // Kernel threads appear as processes on Linux; htop hides them by default.
        if p.thread_kind().is_some() {
            continue;
        }

        if matches!(p.status(), sysinfo::ProcessStatus::Run) {
            running += 1;
        }

        // A uid on Unix, a SID on Windows.
        let user = p.user_id().map(|u| owner(&users, u)).unwrap_or_default();
        let name = p.name().to_string_lossy().into_owned();
        let cmd = cmd_line(p);

        if !needle.is_empty()
            && !name.to_lowercase().contains(&needle)
            && !cmd.to_lowercase().contains(&needle)
            && !user.to_lowercase().contains(&needle)
        {
            continue;
        }

        #[allow(clippy::cast_precision_loss, reason = "an approximate figure for display; f64 precision is enough")]
        let mem_pct = if mem_total > 0 { p.memory() as f64 * 100.0 / mem_total as f64 } else { 0.0 };
        let row = json!({
            "pid": pid.as_u32(),
            "ppid": p.parent().map(sysinfo::Pid::as_u32),
            "user": user,
            "state": state_letter(p.status()),
            "cpu": (p.cpu_usage() * 10.0).round() / 10.0,
            "mem": p.memory(),
            "virt": p.virtual_memory(),
            "mem_pct": (mem_pct * 10.0).round() / 10.0,
            "time": p.run_time(),
            "started": p.start_time(),
            "name": name,
            "cmd": cmd,
        });
        rows.push((p.cpu_usage(), p.memory(), pid.as_u32(), p.run_time(), name, row));
    }

    let tasks = rows.len();

    match sort {
        "mem" => rows.sort_by_key(|r| std::cmp::Reverse(r.1)),
        "pid" => rows.sort_by_key(|r| r.2),
        "time" => rows.sort_by_key(|r| std::cmp::Reverse(r.3)),
        "name" => rows.sort_by_key(|r| r.4.to_lowercase()),
        _ => rows.sort_by(|a, b| b.0.total_cmp(&a.0).then(b.1.cmp(&a.1))),
    }

    let limit = usize::try_from(limit.clamp(1, MAX_LIMIT)).unwrap_or(100);

    // Priority only for the rows returned: it costs a file read per process.
    let processes: Vec<Value> = rows
        .into_iter()
        .take(limit)
        .map(|(_, _, pid, _, _, mut row)| {
            add_priority(&mut row, pid);
            row
        })
        .collect();

    json!({
        "summary": {
            "os": std::env::consts::OS,
            "cpus": cpus.iter().map(|c| (c * 10.0).round() / 10.0).collect::<Vec<_>>(),
            "cpu_total": (cpu_total * 10.0).round() / 10.0,
            "load": load,
            "mem_total": mem_total,
            "mem_used": mem_used,
            "swap_total": swap_total,
            "swap_used": swap_used,
            "tasks": task_count().unwrap_or(all.len()),
            "running": running,
            "uptime": System::uptime(),
        },
        "actions": capabilities(),
        "matched": tasks,
        "processes": processes,
    })
}
