use forge_proto::messages::ProcessAction;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use super::sampler::{parse_nice, parse_task_count};
use super::*;

/// `/proc/<pid>/stat` handles this process holds.
#[cfg(target_os = "linux")]
fn open_stat_files() -> usize {
    std::fs::read_dir("/proc/self/fd")
        .map(|d| {
            d.filter_map(Result::ok)
                .filter_map(|e| std::fs::read_link(e.path()).ok())
                .filter(|t| t.starts_with("/proc") && t.ends_with("stat"))
                .count()
        })
        .unwrap_or(0)
}

/// The sampler reads every process each minute but keeps no
/// `/proc/<pid>/stat` open between reads (sysinfo's default kept one per
/// process: over 1,000 open files on a busy host).
#[cfg(target_os = "linux")]
#[test]
fn the_sampler_keeps_no_process_files_open() {
    let mut kids: Vec<_> = (0..20).filter_map(|_| std::process::Command::new("sleep").arg("30").spawn().ok()).collect();
    let rows = top(5);
    let _ = snapshot("cpu", 50, "");
    let rows_again = top(5);
    let open = open_stat_files();

    for k in &mut kids {
        let _ = k.kill();
        let _ = k.wait();
    }

    assert!(!rows.is_empty() && !rows_again.is_empty(), "processes were read");
    assert!(open <= 2, "{open} /proc/<pid>/stat files held open after sampling");
}

#[test]
fn snapshot_lists_this_process_and_respects_limit_and_filter() {
    let v = snapshot("cpu", 5, "");

    // `FORGE_PRINT_SNAPSHOT=1 cargo test … -- --nocapture` shows a real listing.
    if std::env::var_os("FORGE_PRINT_SNAPSHOT").is_some() {
        eprintln!("{}", serde_json::to_string_pretty(&snapshot("mem", 12, "")).unwrap_or_default());
    }

    assert!(v["processes"].as_array().is_some_and(|p| !p.is_empty() && p.len() <= 5));
    assert!(v["summary"]["mem_total"].as_u64().is_some_and(|m| m > 0));
    assert_eq!(v["summary"]["os"], std::env::consts::OS);
    assert!(v["actions"]["signals"].as_array().is_some_and(|s| s.iter().any(|x| x == "kill")));

    if cfg!(windows) {
        assert!(v["summary"]["load"].is_null(), "no load average on Windows");
    } else {
        assert_eq!(v["summary"]["load"].as_array().map(Vec::len), Some(3));
    }

    let none = snapshot("pid", 50, "no-such-process-name-xyz");
    assert_eq!(none["processes"].as_array().map(Vec::len), Some(0));
    let me = std::process::id();
    let all = snapshot("pid", MAX_LIMIT, "");
    let rows = all["processes"].as_array().cloned().unwrap_or_default();
    let mine = rows.iter().find(|r| r["pid"] == me);
    assert!(mine.is_some() || all["matched"].as_u64() > Some(u64::from(MAX_LIMIT)));

    if let Some(r) = mine {
        assert!(r["started"].as_u64().is_some_and(|t| t > 0));
        assert!(!r["user"].as_str().unwrap_or_default().is_empty(), "owner resolved: {r}");

        if cfg!(windows) {
            assert!(r["state"].is_null());
        }

        if cfg!(target_os = "linux") {
            assert!(r["nice"].is_i64(), "{r}");
        }
    }
}

/// A process that keeps one core busy shows that in the first list that has
/// it, also right after the scan for the node history, and its CPU time is
/// not the time since it started.
#[test]
fn a_busy_process_is_shown_as_busy() {
    let mut cmd = std::process::Command::new(if cfg!(windows) { "powershell" } else { "sh" });

    if cfg!(windows) {
        cmd.args(["-NoProfile", "-Command", "while ($true) {}"]);
    } else {
        cmd.args(["-c", "while :; do :; done"]);
    }

    let Ok(mut busy) = cmd.spawn() else { panic!("could not start a busy process") };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);

    // Other tests share the machine: a tenth of a core is proof enough.
    let row = loop {
        let _ = top(5);
        let all = snapshot("cpu", MAX_LIMIT, "");
        let row = all["processes"].as_array().and_then(|p| p.iter().find(|r| r["pid"] == busy.id()).cloned());

        if row.as_ref().is_some_and(|r| r["cpu"].as_f64() > Some(10.0) && r["cpu_time"].as_u64() > Some(0)) {
            assert!(all["summary"]["cpu_processes"].as_f64() > Some(0.0));
            break row;
        }

        if std::time::Instant::now() > deadline {
            break row.filter(|_| false);
        }

        std::thread::sleep(std::time::Duration::from_millis(100));
    };

    let _ = busy.kill();
    let _ = busy.wait();
    let row = row.expect("the busy process was never shown as busy");
    assert!(row["cpu_time"].as_u64() <= row["time"].as_u64().map(|t| t + 2), "{row}");
}

#[test]
fn a_cut_name_is_completed_from_the_command_line() {
    let full = |name, program| sampler::uncut(name, program);
    assert_eq!(full("forge-agent-hel", "/usr/local/bin/forge-agent-helper").as_deref(), Some("forge-agent-helper"));
    assert_eq!(full("nginx", "/usr/sbin/nginx-debug"), None, "not cut");
    assert_eq!(full("systemd-journal", "/usr/lib/systemd/systemd-journald").as_deref(), Some("systemd-journald"));
    assert_eq!(full("a-worker-thread", "/usr/bin/other"), None, "a name the process gave itself");
}

#[cfg(unix)]
#[test]
fn a_user_of_a_container_is_not_looked_up_on_the_node() {
    let users = std::collections::HashMap::from([
        ("0".to_owned(), "root".to_owned()),
        ("999".to_owned(), "somebody-else".to_owned()),
    ]);
    let name = |uid: &str, inside| uid.parse().map(|u| sampler::owner(&users, &u, inside)).expect("a uid");
    assert_eq!(name("999", false), "somebody-else");
    assert_eq!(name("999", true), "999");
    assert_eq!(name("0", true), "root");
    assert_eq!(name("1234", false), "1234");
}

#[test]
fn nice_is_field_19_even_with_odd_command_names() {
    let stat = "4242 (a) b (c)) S 1 4242 4242 0 -1 4194560 100 0 0 0 1 2 0 0 20 5 1 0 12345 0 0";
    assert_eq!(parse_nice(stat), Some(5));
    assert_eq!(parse_nice("garbage"), None);
}

fn wire(op: &str) -> ProcessAction {
    ProcessAction { op: op.into(), pid: 4242, start_time: 1_700_000_000, ..Default::default() }
}

#[test]
fn actions_are_parsed_and_checked_per_os() {
    let mut w = wire("signal");
    w.signal = "term".into();
    w.tree = true;
    assert_eq!(
        ProcessOp::from_wire(&w).ok(),
        Some(ProcessOp::Signal { pid: 4242, start_time: 1_700_000_000, signal: Signal::Term, tree: true })
    );
    w.signal = "stop".into();
    assert!(ProcessOp::from_wire(&w).is_err(), "only the listed signals");
    assert!(ProcessOp::from_wire(&wire("exec")).is_err());
    let zero = ProcessOp::Signal { pid: 0, start_time: 1, signal: Signal::Kill, tree: false };
    assert!(zero.validate_for(false).is_err() && zero.validate_for(true).is_err());

    let nice = |n| ProcessOp::Nice { pid: 9, start_time: 1, nice: n };
    assert!(nice(-20).validate_for(false).is_ok() && nice(19).validate_for(false).is_ok());
    assert!(nice(-21).validate_for(false).is_err() && nice(20).validate_for(false).is_err());
    assert!(nice(0).validate_for(true).is_err(), "Windows has no nice");
    let class = ProcessOp::PriorityClass { pid: 9, start_time: 1, class: PriorityClass::High };
    assert!(class.validate_for(true).is_ok() && class.validate_for(false).is_err());
    let sig = |signal| ProcessOp::Signal { pid: 9, start_time: 1, signal, tree: false };
    assert!(sig(Signal::Term).validate_for(true).is_ok() && sig(Signal::Kill).validate_for(true).is_ok());
    assert!(sig(Signal::Hup).validate_for(true).is_err() && sig(Signal::Int).validate_for(true).is_err());
    assert!(sig(Signal::Hup).validate_for(false).is_ok());
    let mut c = wire("priority_class");
    c.class = "realtime".into();
    assert!(ProcessOp::from_wire(&c).is_err(), "realtime is never set");
}

#[test]
fn priority_classes_map_to_win32_values() {
    let expect = [(0x40, "idle"), (0x4000, "below_normal"), (0x20, "normal"), (0x8000, "above_normal"), (0x80, "high")];

    for (v, name) in expect {
        let c = PriorityClass::parse(name);
        assert_eq!(c.map(PriorityClass::win32), Some(v), "{name}");
        assert_eq!(PriorityClass::name_of_win32(v), Some(name));
    }

    assert_eq!(PriorityClass::name_of_win32(0x100), Some("realtime"));
    assert_eq!(PriorityClass::parse("realtime"), None);
    assert_eq!(PriorityClass::name_of_win32(7), None);
}

#[test]
fn protected_processes_are_refused() {
    // Every Windows critical process, by name (any case, with or without
    // `.exe`) and PID 4 whatever its name. Ending one stops Windows, so
    // these are never tried live on a workstation.
    for (pid, name) in [
        (4, "System"),
        (612, "lsass.exe"),
        (700, "CSRSS.EXE"),
        (701, "csrss"),
        (800, "winlogon.exe"),
        (90, "smss.exe"),
        (550, "wininit.exe"),
        (640, "services.exe"),
        (130, "Registry"),
        (2000, "Memory Compression"),
        (140, "Secure System"),
        (900, "LsaIso.exe"),
        (4, "renamed"),
    ] {
        assert!(protected_reason(pid, Some(1), name, true).is_some(), "{name}");
    }

    assert!(protected_reason(5000, Some(1), "notepad.exe", true).is_none());

    // Linux: init, kernel threads, and nothing else by name.
    assert!(protected_reason(1, None, "systemd", false).is_some());
    assert!(protected_reason(2, Some(0), "kthreadd", false).is_some());
    assert!(protected_reason(35, Some(2), "kworker/0:1", false).is_some());
    assert!(protected_reason(900, Some(1), "nginx", false).is_none());
    assert!(protected_reason(900, Some(1), "lsass", false).is_none(), "Windows names only on Windows");

    // Forge's own components, on both.
    for name in ["forge-agent", "forge-agent-hel", "forge-server", "forge-agent.exe", "Forge-Plugin-Runner"] {
        assert!(protected_reason(1234, Some(1), name, false).is_some(), "{name}");
        assert!(protected_reason(1234, Some(1), name, true).is_some(), "{name}");
    }

    assert!(protected_reason(1234, Some(1), "forgejo", false).is_none());
    assert!(protected_reason(0, None, "idle", false).is_some());
}

#[test]
fn a_reused_pid_or_a_protected_process_is_refused_before_acting() {
    let me = std::process::id();
    let wrong = ProcessOp::Signal { pid: me, start_time: 1, signal: Signal::Kill, tree: false };
    assert!(run(&wrong).is_err_and(|e| e.to_string().contains("no longer the one listed")), "stale start time");
    let missing = ProcessOp::Signal { pid: u32::MAX - 7, start_time: 1, signal: Signal::Kill, tree: false };
    assert!(run(&missing).is_err_and(|e| e.to_string().contains("not running")));
}

#[test]
fn a_tree_lists_the_parent_before_its_children() {
    // A child of this test process, so the tree has two levels.
    let child = if cfg!(windows) {
        std::process::Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn()
    } else {
        std::process::Command::new("sleep").arg("30").spawn()
    };

    let Ok(mut child) = child else { panic!("could not start a child process: {child:?}") };
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let me = std::process::id();
    let list: Vec<u32> = targets(&sys, me, true).into_iter().map(|t| t.0).collect();
    let _ = child.kill();
    let _ = child.wait();
    assert_eq!(list.first(), Some(&me), "the target comes first: {list:?}");
    assert!(list.contains(&child.id()), "the child is in the tree: {list:?}");
    assert_eq!(targets(&sys, me, false).len(), 1);
}

/// The refusals a process action reports, as the control plane shows them.
#[test]
fn process_refusal_messages_are_pinned() {
    let text = |a: ProcessAction| ProcessOp::from_wire(&a).unwrap_err().to_string();

    assert_eq!(text(ProcessAction { signal: "usr1".into(), ..wire("signal") }), "unknown signal `usr1`");
    assert_eq!(text(ProcessAction { class: "max".into(), ..wire("priority_class") }), "unknown priority class `max`");
    assert_eq!(text(wire("pause")), "unknown process action `pause`");
    assert_eq!(
        text(ProcessAction { pid: 0, signal: "term".into(), ..wire("signal") }),
        "PID 0 is not a process Forge can act on"
    );

    let nice = |nice| ProcessOp::Nice { pid: 7, start_time: 1, nice };
    let class = ProcessOp::PriorityClass { pid: 7, start_time: 1, class: PriorityClass::High };
    let hup = ProcessOp::Signal { pid: 7, start_time: 1, signal: Signal::Hup, tree: false };
    let msg = |op: &ProcessOp, windows| op.validate_for(windows).unwrap_err().to_string();
    assert_eq!(msg(&nice(40), false), "nice must be -20 to 19, not 40");
    assert_eq!(msg(&nice(5), true), "Windows uses priority classes, not nice values");
    assert_eq!(msg(&class, false), "priority classes are for Windows; use nice");
    assert_eq!(msg(&hup, true), "Windows has no `hup` signal; use `term` (End task) or `kill` (End process)");
    assert_eq!(
        stale_message(7).to_string(),
        "process 7 is no longer the one listed: it exited and the PID was reused (refresh the list)"
    );
}

/// Each refusal of a process action, with the kind the control plane
/// receives.
#[test]
fn process_refusal_kinds_are_pinned() {
    use crate::error::seen;

    let parsed = |a: ProcessAction| seen(ProcessOp::from_wire(&a).unwrap_err());
    let invalid = |t: &str| ("Invalid", t.to_owned());
    let unsupported = |t: &str| ("Unsupported", t.to_owned());
    assert_eq!(parsed(ProcessAction { signal: "usr1".into(), ..wire("signal") }), invalid("unknown signal `usr1`"));
    assert_eq!(
        parsed(ProcessAction { class: "max".into(), ..wire("priority_class") }),
        invalid("unknown priority class `max`")
    );
    assert_eq!(parsed(wire("pause")), invalid("unknown process action `pause`"));
    assert_eq!(
        parsed(ProcessAction { pid: 0, signal: "term".into(), ..wire("signal") }),
        invalid("PID 0 is not a process Forge can act on")
    );

    let nice = |nice| ProcessOp::Nice { pid: 7, start_time: 1, nice };
    let class = ProcessOp::PriorityClass { pid: 7, start_time: 1, class: PriorityClass::High };
    let hup = ProcessOp::Signal { pid: 7, start_time: 1, signal: Signal::Hup, tree: false };
    let checked = |op: &ProcessOp, windows| seen(op.validate_for(windows).unwrap_err());
    assert_eq!(checked(&nice(40), false), invalid("nice must be -20 to 19, not 40"));
    assert_eq!(checked(&nice(5), true), unsupported("Windows uses priority classes, not nice values"));
    assert_eq!(checked(&class, false), unsupported("priority classes are for Windows; use nice"));
    assert_eq!(
        checked(&hup, true),
        unsupported("Windows has no `hup` signal; use `term` (End task) or `kill` (End process)")
    );

    let stale = "process 7 is no longer the one listed: it exited and the PID was reused (refresh the list)";
    assert_eq!(seen(stale_message(7)), ("NotFound", stale.to_owned()));
}

/// The refusals of running an action, with the kind the control plane
/// receives.
#[test]
fn run_refusal_kinds_are_pinned() {
    use crate::error::seen;

    let me = std::process::id();
    let wrong = ProcessOp::Signal { pid: me, start_time: 1, signal: Signal::Kill, tree: false };
    let stale =
        format!("process {me} is no longer the one listed: it exited and the PID was reused (refresh the list)");
    assert_eq!(seen(run(&wrong).unwrap_err()), ("NotFound", stale));

    let pid = u32::MAX - 7;
    let missing = ProcessOp::Signal { pid, start_time: 1, signal: Signal::Kill, tree: false };
    let gone = format!("process {pid} is not running (refresh the list)");
    assert_eq!(seen(run(&missing).unwrap_err()), ("NotFound", gone));
}

/// Init is refused before any signal is sent, as a denial.
#[cfg(target_os = "linux")]
#[test]
fn a_protected_target_is_denied() {
    use crate::error::seen;

    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let Some(init) = sys.process(sysinfo::Pid::from_u32(1)) else { return };
    let op = ProcessOp::Signal { pid: 1, start_time: init.start_time(), signal: Signal::Term, tree: false };
    let e = run(&op).unwrap_err();

    assert_eq!(seen(e), ("Denied", "refused: PID 1 is the init system".to_owned()));
}

/// The Linux platform's refusals, with the kind the control plane receives.
#[cfg(target_os = "linux")]
#[test]
fn linux_platform_refusals_are_pinned() {
    use crate::error::seen;

    let bad = format!("invalid PID {}", u32::MAX);
    assert_eq!(seen(platform::signal(u32::MAX, 1, Signal::Term).unwrap_err()), ("Invalid", bad.clone()));
    assert_eq!(seen(platform::nice(u32::MAX, 1, 0).unwrap_err()), ("Invalid", bad));

    let e = platform::priority_class(7, 1, PriorityClass::High).unwrap_err();
    assert_eq!(seen(e), ("Unsupported", "priority classes are for Windows; use nice".to_owned()));
}

/// The list holds processes only, and `tasks` still counts the threads.
#[test]
fn threads_are_counted_but_not_listed() {
    let (stop, wait) = std::sync::mpsc::channel::<()>();
    let thread = std::thread::spawn(move || {
        let _ = wait.recv();
    });
    let v = snapshot("pid", 500, "");
    let sampled = sampler::sampler().lock().map(|s| s.sys.processes().values().filter(|p| is_thread(p)).count());
    drop(stop);
    thread.join().unwrap();

    assert_eq!(sampled.ok(), Some(0), "no user threads are sampled");
    let rows = v["processes"].as_array().unwrap();
    assert!(v["summary"]["tasks"].as_u64().unwrap() >= rows.len() as u64);

    // Kernel threads (children of kthreadd, pid 2) stay hidden.
    assert!(rows.iter().all(|r| r["pid"] != 2 && r["ppid"] != 2), "{rows:?}");
}

fn is_thread(p: &sysinfo::Process) -> bool {
    matches!(p.thread_kind(), Some(sysinfo::ThreadKind::Userland))
}

#[test]
fn the_task_count_is_the_total_of_loadavg() {
    assert_eq!(parse_task_count("0.20 0.18 0.12 3/1234 11206\n"), Some(1234));
    assert_eq!(parse_task_count("0.20 0.18 0.12"), None);
    assert_eq!(parse_task_count(""), None);
}
