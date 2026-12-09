//! The worker process: what it is sent, what it answers, and how it confines itself.

use super::*;

/// What the helper hands the worker on stdin.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Job {
    pub(crate) argv: Vec<String>,
    /// A shell probe's script, read by its interpreter.
    pub(crate) stdin: Option<String>,
    /// The app's account name (for `USER` and `LOGNAME`).
    pub(crate) account: String,
}

/// The worker's one-line answer.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Answer {
    /// Landlock: `full`, `partial`, `none` or `error: <reason>`.
    pub(crate) confined: String,
    /// The Landlock ABI of the kernel the worker confined itself
    /// under (0: none).
    pub(crate) abi: u8,
    pub(crate) outcome: WorkerOutcome,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub(crate) enum WorkerOutcome {
    /// The worker is not the app's account, or got no valid command.
    Refused {
        reason: String,
    },
    /// Landlock is not enforced as required: nothing was started.
    NotConfined,
    StartFailed {
        detail: String,
    },
    Exited {
        code: i32,
        output: Vec<u8>,
    },
    Signaled {
        signal: i32,
    },
}

/// The worker argument that lets it run without Landlock (test builds).
pub(crate) const UNCONFINED_OK: &str = "--unconfined-ok";

/// `forge-agent-helper health-worker <uid> <gid> <base> <timeout-secs>`:
/// one command from stdin, its answer as one JSON line on stdout.
#[must_use]
pub fn worker_main(args: &[String]) -> i32 {
    let mut confined = (String::from("not attempted"), 0);
    let outcome = worker(args, &mut confined).unwrap_or_else(|e| WorkerOutcome::Refused { reason: e.to_string() });
    match serde_json::to_string(&Answer { confined: confined.0, abi: confined.1, outcome }) {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(_) => 1,
    }
}

/// Splits off the test-only argument; release builds know no such one.
#[cfg(feature = "test-unconfined")]
pub(crate) fn unconfined_ok(args: &[String]) -> (&[String], bool) {
    match args.split_last() {
        Some((last, rest)) if last == UNCONFINED_OK => (rest, true),
        _ => (args, false),
    }
}

#[cfg(not(feature = "test-unconfined"))]
pub(crate) const fn unconfined_ok(args: &[String]) -> (&[String], bool) {
    (args, false)
}

/// Why the worker started nothing. The helper logs the sentence and
/// answers `Refusal::WorkerFailed` for every one of them.
#[derive(Debug, thiserror::Error)]
pub(crate) enum WorkerError {
    #[error("usage: health-worker <uid> <gid> <base> <timeout-secs>")]
    Usage,
    #[error("bad {0}")]
    Argument(&'static str),
    /// Not every id of this process is the app's (the file worker's check).
    #[error("{0}")]
    Identity(crate::error::AgentError),
    #[error("the command is too large")]
    TooLarge,
    #[error("invalid command: {0}")]
    Command(#[from] serde_json::Error),
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

pub(crate) fn worker(args: &[String], confined: &mut (String, u8)) -> Result<WorkerOutcome, WorkerError> {
    let (args, unconfined_ok) = unconfined_ok(args);
    let [uid, gid, base, timeout] = args else { return Err(WorkerError::Usage) };
    let uid: u32 = uid.parse().map_err(|_| WorkerError::Argument("uid"))?;
    let gid: u32 = gid.parse().map_err(|_| WorkerError::Argument("gid"))?;
    let timeout: u64 = timeout.parse().map_err(|_| WorkerError::Argument("timeout"))?;
    let status = std::fs::read_to_string("/proc/self/status")?;
    crate::files::app_worker::check_identity(&status, uid, gid).map_err(WorkerError::Identity)?;
    limit_resources(timeout);

    // Before anything is started: Landlock binds this process and every
    // child, and sets `no_new_privs`, so no setuid program gains rights.
    let abi = landlock_abi();
    *confined = (confine(base), abi);
    let enforced = abi >= MIN_LANDLOCK_ABI && matches!(confined.0.as_str(), "full" | "partial");
    if !enforced && !unconfined_ok {
        return Ok(WorkerOutcome::NotConfined);
    }

    let mut input = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(std::io::stdin(), MAX_JOB as u64 + 1), &mut input)?;

    if input.len() > MAX_JOB {
        return Err(WorkerError::TooLarge);
    }

    let job: Job = serde_json::from_slice(&input)?;

    Ok(run_command(&job, base))
}

/// Starts the command in the app's folder with a minimal environment and
/// waits for it. Its output is read to the end; only the end is kept.
pub(crate) fn run_command(job: &Job, base: &str) -> WorkerOutcome {
    use std::io::{Read as _, Write as _};
    use std::os::unix::process::ExitStatusExt as _;
    let failed = |detail: String| WorkerOutcome::StartFailed { detail };
    let Some((program, rest)) = job.argv.split_first() else { return failed("no program".into()) };
    let mut cmd = std::process::Command::new(program);

    // None of the app's own variables: a check gets what any process of
    // the account would find, not the app's secrets.
    cmd.args(rest)
        .env_clear()
        .env("PATH", PATH)
        .env("HOME", base)
        .env("USER", &job.account)
        .env("LOGNAME", &job.account)
        .env("LANG", "C.UTF-8")
        .current_dir(base);

    let (mut reader, writer) = match std::io::pipe() {
        Ok(p) => p,
        Err(e) => return failed(e.to_string()),
    };

    match writer.try_clone() {
        Ok(w) => cmd.stdout(w).stderr(writer),
        Err(e) => return failed(e.to_string()),
    };

    match &job.stdin {
        None => cmd.stdin(std::process::Stdio::null()),
        Some(script) => {
            // A script fits in the pipe's buffer (at most 16 KiB), so
            // writing it before the interpreter starts cannot block.
            let filled = std::io::pipe().and_then(|(r, mut w)| w.write_all(script.as_bytes()).map(|()| r));
            match filled {
                Ok(r) => cmd.stdin(r),
                Err(e) => return failed(e.to_string()),
            }
        }
    };

    let mut child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => return failed(format!("cannot start `{program}`: {e}")),
    };

    // Close this process's ends of the output pipe, or it never ends.
    drop(cmd);
    let mut tail: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 8192];

    loop {
        match reader.read(&mut chunk) {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                tail.extend_from_slice(chunk.get(..n).unwrap_or_default());
                let cut = tail.len().saturating_sub(TAIL);
                tail.drain(..cut);
            }
        }
    }

    match child.wait() {
        Ok(s) => match (s.code(), s.signal()) {
            (Some(code), _) => WorkerOutcome::Exited { code, output: tail },
            (None, Some(signal)) => WorkerOutcome::Signaled { signal },
            (None, None) => failed("the command ended without a status".into()),
        },
        Err(e) => failed(e.to_string()),
    }
}

/// The Landlock ABI this kernel has (0: none), found by asking for one
/// right of each version as a hard requirement. Creating a ruleset
/// restricts nothing.
#[must_use]
pub fn landlock_abi() -> u8 {
    use landlock::{AccessFs, AccessNet, CompatLevel, Compatible, Ruleset, RulesetAttr, Scope};
    let hard = || Ruleset::default().set_compatibility(CompatLevel::HardRequirement);
    let fs = |right: AccessFs| hard().handle_access(right).and_then(|r| r.create()).is_ok();

    if hard().handle_access(AccessFs::Execute).and_then(|r| r.scope(Scope::Signal)).and_then(|r| r.create()).is_ok() {
        6
    } else if fs(AccessFs::IoctlDev) {
        5
    } else if hard().handle_access(AccessNet::BindTcp).and_then(|r| r.create()).is_ok() {
        4
    } else if fs(AccessFs::Truncate) {
        3
    } else if fs(AccessFs::Refer) {
        2
    } else {
        u8::from(fs(AccessFs::Execute))
    }
}

/// Landlock: read and execute beneath the system folders and the app's
/// folder, read a few devices, write only to `/dev/null`. No rule
/// allows creating, writing, truncating, renaming or removing a file
/// anywhere, and every filesystem right through ABI 3 (truncate) is a
/// hard requirement: a kernel without them is an error here, never a
/// weaker run. Device ioctls (ABI 5) and the scoping of signals and
/// abstract UNIX sockets (ABI 6) are added where the kernel has them.
/// Not covered by Landlock at any ABI: changing the mode, owner or
/// times of a file the account owns, connecting to a socket by path,
/// and the network, which is left open because most checks ask the app
/// over it. Returns the level reached, or `error: <reason>`.
pub(crate) fn confine(base: &str) -> String {
    use landlock::{
        ABI, Access, AccessFs, CompatLevel, Compatible, Ruleset, RulesetAttr, RulesetCreatedAttr, RulesetError,
        RulesetStatus, Scope, path_beneath_rules,
    };
    let read = AccessFs::from_read(ABI::V3);
    let null = AccessFs::ReadFile | AccessFs::WriteFile | AccessFs::Truncate | AccessFs::IoctlDev;
    let status = (|| -> Result<RulesetStatus, RulesetError> {
        Ok(Ruleset::default()
            .set_compatibility(CompatLevel::HardRequirement)
            .handle_access(AccessFs::from_all(ABI::V3))?
            .set_compatibility(CompatLevel::BestEffort)
            .handle_access(AccessFs::IoctlDev)?
            .scope(Scope::AbstractUnixSocket | Scope::Signal)?
            .create()?
            .add_rules(path_beneath_rules(SYSTEM.iter().copied().chain([base]), read))?
            .add_rules(path_beneath_rules(DEVICES, AccessFs::ReadFile))?
            .add_rules(path_beneath_rules(["/dev/null"], null))?
            .restrict_self()?
            .ruleset)
    })();

    match status {
        Ok(RulesetStatus::FullyEnforced) => "full".into(),
        Ok(RulesetStatus::PartiallyEnforced) => "partial".into(),
        Ok(RulesetStatus::NotEnforced) => "none".into(),
        Err(e) => format!("error: {}", e.to_string().chars().take(200).collect::<String>()),
    }
}

/// No core dumps, bounded open files, CPU time and file size. Best
/// effort: the helper's timeout and the cage hold either way.
pub(crate) fn limit_resources(timeout_secs: u64) {
    use rustix::process::{Resource, Rlimit, setrlimit};
    let set = |r: Resource, v: u64| {
        let _ = setrlimit(r, Rlimit { current: Some(v), maximum: Some(v) });
    };
    set(Resource::Core, 0);
    set(Resource::Nofile, 256);
    set(Resource::Cpu, timeout_secs.saturating_add(5));
    set(Resource::Fsize, 16 * 1024 * 1024);
}
