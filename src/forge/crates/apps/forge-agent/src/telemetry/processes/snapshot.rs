//! The process list (`ProcessList`) and the top processes of a heartbeat.

use std::collections::HashMap;

use serde::Serialize;
use serde_json::{Value, json};
use sysinfo::System;

use super::PriorityClass;
use super::placement::placement;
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

/// The `n` processes using the most CPU and the `n` using the most memory
/// (their union), for the per-minute node history. Kernel threads are skipped.
#[must_use]
pub fn top(n: usize) -> Vec<forge_proto::messages::TopProcess> {
    let Ok(mut s) = sampler().lock() else { return Vec::new() };
    s.read_minute();
    #[cfg(unix)]
    let users = user_names(&mut s);
    #[cfg(not(unix))]
    let users: HashMap<String, String> = HashMap::new();
    let cpu = |pid: &sysinfo::Pid| s.minute.percent(pid.as_u32());
    let all: Vec<(&sysinfo::Pid, &sysinfo::Process)> =
        s.sys.processes().iter().filter(|(_, p)| p.thread_kind().is_none()).collect();
    let mut by_cpu: Vec<usize> = (0..all.len()).collect();
    by_cpu.sort_by(|a, b| cpu(all[*b].0).total_cmp(&cpu(all[*a].0)));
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

            let in_container = placement(pid.as_u32()).container.is_some();

            forge_proto::messages::TopProcess {
                pid: pid.as_u32(),
                name: full_name(p),
                user: p.user_id().map(|u| owner(&users, u, in_container)).unwrap_or_default(),
                cpu_percent: cpu(pid),
                mem_bytes: p.memory(),
                cmd,
            }
        })
        .collect()
}

/// One process of the list. Every field is described in the REST API
/// reference.
#[derive(Debug, Serialize)]
struct Row {
    pid: u32,
    ppid: Option<u32>,
    user: String,
    state: Option<&'static str>,
    cpu: f64,
    mem: u64,
    virt: u64,
    mem_pct: f64,
    /// Seconds since the process started.
    time: u64,
    /// Seconds of CPU time used since it started.
    cpu_time: u64,
    started: u64,
    #[cfg(target_os = "linux")]
    nice: Option<i64>,
    name: String,
    cmd: String,
    container: Option<String>,
    unit: Option<String>,
}

impl Row {
    /// Whether the name, command line or user holds `needle` (lower case).
    fn matches(&self, needle: &str) -> bool {
        needle.is_empty() || [&self.name, &self.cmd, &self.user].iter().any(|t| t.to_lowercase().contains(needle))
    }
}

/// One decimal, without the noise a widened `f32` carries.
fn tenths(v: f64) -> f64 {
    (v * 10.0).round() / 10.0
}

/// Every process except kernel threads, which htop hides by default too.
fn rows(s: &Sampler, users: &HashMap<String, String>) -> Vec<Row> {
    let mem_total = s.sys.total_memory();

    s.sys
        .processes()
        .iter()
        .filter(|(_, p)| p.thread_kind().is_none())
        .map(|(pid, p)| {
            let place = placement(pid.as_u32());

            #[allow(clippy::cast_precision_loss, reason = "an approximate figure for display; f64 precision is enough")]
            let mem_pct = if mem_total > 0 { p.memory() as f64 * 100.0 / mem_total as f64 } else { 0.0 };

            Row {
                pid: pid.as_u32(),
                ppid: p.parent().map(sysinfo::Pid::as_u32),
                // A uid on Unix, a SID on Windows.
                user: p.user_id().map(|u| owner(users, u, place.container.is_some())).unwrap_or_default(),
                state: state_letter(p.status()),
                cpu: tenths(f64::from(s.live.percent(pid.as_u32()))),
                mem: p.memory(),
                virt: p.virtual_memory(),
                mem_pct: tenths(mem_pct),
                time: p.run_time(),
                cpu_time: p.accumulated_cpu_time() / 1000,
                started: p.start_time(),
                #[cfg(target_os = "linux")]
                nice: None,
                name: full_name(p),
                cmd: cmd_line(p),
                container: place.container,
                unit: place.unit,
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
    s.read_live();
    #[cfg(unix)]
    let users = user_names(&mut s);
    #[cfg(not(unix))]
    let users: HashMap<String, String> = HashMap::new();
    let mut rows = rows(&s, &users);

    let processes = rows.len();
    let running = rows.iter().filter(|r| r.state == Some("R")).count();
    let cpus: Vec<f64> = s.cpu.cpus().iter().map(|c| tenths(f64::from(c.cpu_usage()))).collect();
    let cpu_processes = rows.iter().map(|r| r.cpu).sum::<f64>() / f64::from(cores(&s.cpu));

    // Windows has no load average (sysinfo reports zeros): none, not 0.00.
    let load = (!cfg!(windows)).then(|| {
        let l = System::load_average();
        [l.one, l.five, l.fifteen]
    });

    let needle = filter.trim().to_lowercase();
    rows.retain(|r| r.matches(&needle));
    let matched = rows.len();

    match sort {
        "mem" => rows.sort_by_key(|r| std::cmp::Reverse(r.mem)),
        "pid" => rows.sort_by_key(|r| r.pid),
        "time" => rows.sort_by_key(|r| std::cmp::Reverse(r.time)),
        "name" => rows.sort_by_key(|r| r.name.to_lowercase()),
        _ => rows.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.mem.cmp(&a.mem))),
    }

    rows.truncate(usize::try_from(limit.clamp(1, MAX_LIMIT)).unwrap_or(100));

    // Priority only for the rows returned: it costs a file read per process.
    #[cfg(target_os = "linux")]
    for r in &mut rows {
        r.nice = nice_of(r.pid);
    }

    json!({
        "summary": {
            "os": std::env::consts::OS,
            "cpus": cpus,
            "cpu_total": tenths(f64::from(s.cpu.global_cpu_usage())),
            "cpu_processes": tenths(cpu_processes),
            "load": load,
            "mem_total": s.sys.total_memory(),
            "mem_used": s.sys.used_memory(),
            "swap_total": s.sys.total_swap(),
            "swap_used": s.sys.used_swap(),
            "processes": processes,
            "tasks": task_count().unwrap_or(processes),
            "running": running,
            "uptime": System::uptime(),
        },
        "actions": capabilities(),
        "matched": matched,
        "processes": rows,
    })
}
