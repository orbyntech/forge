//! Which process belongs to which terminal, and what is worth recording.

use std::collections::HashMap;
use std::sync::Arc;

use forge_proto::messages::SessionCommand;

use forge_secrets::redact;

/// Longest command line read from a process, in bytes.
pub(super) const MAX_CMDLINE: usize = 32 * 1024;
/// Longest command recorded, in characters.
const MAX_COMMAND: usize = 4_000;
/// Longest working directory recorded, in characters.
const MAX_DIRECTORY: usize = 512;
/// Commands recorded per terminal and minute: the ones somebody typed, and
/// the ones scripts started. The rest is counted.
const TYPED_PER_MINUTE: u32 = 600;
const STARTED_PER_MINUTE: u32 = 120;

const HELPER: &str = "/usr/local/bin/forge-agent-helper";
const SHELLS: &[&str] = &["sh", "bash", "dash", "ash", "zsh", "fish", "ksh", "mksh", "csh", "tcsh", "busybox"];

/// One process, as `/proc/<pid>/stat` has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Process {
    pub(super) name: String,
    pub(super) parent: u32,
    /// The process group: a shell gives each command line its own.
    pub(super) group: u32,
    /// When it started, which tells a reused pid apart.
    pub(super) started: u64,
}

/// Who a process belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct User {
    /// Who started it.
    pub(super) real: u32,
    /// Whose rights it uses now.
    pub(super) effective: u32,
}

/// Looks processes up.
pub(super) trait Processes {
    fn process(&self, pid: u32) -> Option<Process>;
    fn arguments(&self, pid: u32) -> Vec<String>;
    fn user(&self, pid: u32) -> Option<User>;
    fn directory(&self, pid: u32) -> Option<String>;
    /// The file it runs.
    fn program(&self, pid: u32) -> Option<String>;
    fn account(&self, uid: u32) -> Option<String>;
    fn all(&self) -> HashMap<u32, Process>;
}

/// A terminal somebody has open.
#[derive(Debug)]
struct Terminal {
    session: String,
    /// Accounts in a container are not the node's.
    container: bool,
}

#[derive(Debug)]
struct Member {
    terminal: Arc<Terminal>,
    /// `None`: it ended before it could be read.
    started: Option<u64>,
}

/// What a terminal recorded in the current minute.
#[derive(Debug, Default)]
struct Budget {
    minute: i64,
    typed: u32,
    started: u32,
    skipped: u32,
}

impl Budget {
    /// Whether one more may be recorded; if not, it is counted.
    fn take(&mut self, typed: bool, now_ms: i64) -> bool {
        let minute = now_ms / 60_000;
        if minute != self.minute {
            (self.minute, self.typed, self.started) = (minute, 0, 0);
        }

        let (used, max) =
            if typed { (&mut self.typed, TYPED_PER_MINUTE) } else { (&mut self.started, STARTED_PER_MINUTE) };

        if *used >= max {
            self.skipped = self.skipped.saturating_add(1);
            return false;
        }

        *used += 1;

        true
    }
}

/// Follows the processes of open terminals.
#[derive(Debug)]
pub(super) struct Tracker<P> {
    processes: P,
    members: HashMap<u32, Member>,
    budgets: HashMap<String, Budget>,
}

/// A program's name without its path or a login shell's dash.
fn base(program: &str) -> &str {
    program.rsplit('/').next().unwrap_or(program).trim_start_matches('-')
}

fn is_shell(name: &str) -> bool {
    SHELLS.contains(&base(name))
}

fn cut(s: String, max: usize) -> (String, bool) {
    match s.char_indices().nth(max) {
        Some((at, _)) => (s[..at].to_owned(), true),
        None => (s, false),
    }
}

/// The session in a terminal certificate's key id,
/// `forge:<principal>:<node>:<person>:<session>`; servers before 0.1.6 leave
/// the person out.
fn session_of(key_id: &str) -> Option<&str> {
    let session = key_id.strip_prefix("forge:")?.rsplit(':').next()?;

    (session.len() == 32 && session.bytes().all(|b| b.is_ascii_hexdigit())).then_some(session)
}

impl<P: Processes> Tracker<P> {
    pub(super) fn new(processes: P) -> Self {
        Self { processes, members: HashMap::new(), budgets: HashMap::new() }
    }

    /// Follows a container shell from its process on.
    pub(super) fn follow_container(&mut self, session: &str, pid: u32) {
        self.follow(Terminal { session: session.to_owned(), container: true }, pid);
        self.catch_up();
    }

    fn follow(&mut self, terminal: Terminal, pid: u32) {
        let Some(p) = self.processes.process(pid) else { return };

        self.members.insert(pid, Member { terminal: Arc::new(terminal), started: Some(p.started) });
    }

    pub(super) fn forked(&mut self, parent: u32, child: u32) {
        let Some(terminal) = self.members.get(&parent).map(|m| m.terminal.clone()) else { return };

        // Also when it is gone already: what it ran is then counted, and
        // what it started still belongs to the terminal.
        let started = self.processes.process(child).map(|p| p.started);
        self.members.insert(child, Member { terminal, started });
    }

    /// A process ended. With the last one of a terminal, returns how many
    /// commands no later command could report as missing.
    pub(super) fn exited(&mut self, pid: u32, now_ms: i64) -> Option<SessionCommand> {
        let gone = self.members.remove(&pid)?;
        let session = &gone.terminal.session;

        if self.members.values().any(|m| &m.terminal.session == session) {
            return None;
        }

        let skipped = self.budgets.remove(session)?.skipped;

        (skipped > 0).then(|| SessionCommand {
            session: session.clone(),
            at_ms: now_ms,
            // Some of them may have been typed.
            typed: true,
            skipped,
            ..SessionCommand::default()
        })
    }

    /// Compares what is known with the processes that run: after events were
    /// lost, and for what a container shell started before it was followed.
    pub(super) fn catch_up(&mut self) {
        let all = self.processes.all();
        self.members.retain(|pid, m| all.get(pid).is_some_and(|p| Some(p.started) == m.started));

        loop {
            let found: Vec<(u32, Member)> = all
                .iter()
                .filter(|(pid, _)| !self.members.contains_key(pid))
                .filter_map(|(pid, p)| {
                    let terminal = self.members.get(&p.parent)?.terminal.clone();

                    Some((*pid, Member { terminal, started: Some(p.started) }))
                })
                .collect();

            if found.is_empty() {
                return;
            }

            self.members.extend(found);
        }
    }

    /// A process runs a new program: returns what to record of it.
    pub(super) fn executed(&mut self, pid: u32, now_ms: i64) -> Option<SessionCommand> {
        match self.members.get(&pid).map(|m| m.terminal.clone()) {
            Some(t) => self.command(&t, pid, now_ms),
            None => {
                self.signed_in(pid);

                None
            }
        }
    }

    /// sshd asks who may sign in with a certificate: the process that asks
    /// is the parent of everything that connection runs.
    fn signed_in(&mut self, pid: u32) {
        let args = self.processes.arguments(pid);

        let [helper, verb, _user, key_id] = args.as_slice() else { return };
        if helper != HELPER || verb != "ssh-principals" {
            return;
        }

        let Some(session) = session_of(key_id) else { return };
        let Some(sshd) = self.processes.process(pid).map(|p| p.parent) else { return };

        // Anybody can start the helper with these arguments; only the real
        // sshd, started by root, is believed. It asks with the rights of
        // `AuthorizedPrincipalsCommandUser`, so those say nothing.
        let is_sshd = self.processes.program(sshd).is_some_and(|p| base(&p).starts_with("sshd"));
        if is_sshd && self.processes.user(sshd).is_some_and(|u| u.real == 0) && !self.members.contains_key(&sshd) {
            self.follow(Terminal { session: session.to_owned(), container: false }, sshd);
        }
    }

    fn command(&mut self, t: &Terminal, pid: u32, now_ms: i64) -> Option<SessionCommand> {
        let args = self.processes.arguments(pid);
        let me = self.processes.process(pid);
        let parent = me.as_ref().and_then(|p| self.processes.process(p.parent));

        let (Some(me), false) = (me, args.is_empty()) else {
            // It ended before it could be read.
            self.budgets.entry(t.session.clone()).or_default().skipped += 1;
            return None;
        };

        let from_sshd = parent.as_ref().is_some_and(|p| p.name.starts_with("sshd"));
        let at_shell = parent.as_ref().is_some_and(|p| is_shell(&p.name) && p.group != me.group);

        // `forge nodes exec`: sshd hands the command to the login shell.
        let given = match args.as_slice() {
            [shell, c, command] if from_sshd && c == "-c" && is_shell(shell) => Some(command),
            _ => None,
        };

        let typed = at_shell || given.is_some();

        // The shell itself, and what sshd runs at sign-in, are no commands.
        // What somebody typed is never left out for what it says.
        let bare_shell = args.len() == 1 && is_shell(&args[0]);
        let greeting = args.iter().any(|a| a.contains("/etc/update-motd.d"));
        let check = args[0] == HELPER || args[0] == "/usr/sbin/unix_chkpwd";
        if bare_shell || (!typed && (greeting || check)) || args == crate::container_exec::SHELL {
            return None;
        }

        let line = given.map_or_else(|| redact::command_line(&args), |c| redact::text(c));
        let budget = self.budgets.entry(t.session.clone()).or_default();
        if !budget.take(typed, now_ms) {
            return None;
        }

        let skipped = std::mem::take(&mut budget.skipped);
        let uid = self.processes.user(pid).map(|u| u.effective);
        let named = uid.filter(|_| !t.container).and_then(|u| self.processes.account(u));
        let account = match (named, uid) {
            (Some(name), _) => name,
            (None, Some(uid)) => uid.to_string(),
            (None, None) => String::new(),
        };

        let (command, truncated) = cut(line, MAX_COMMAND);

        Some(SessionCommand {
            run: String::new(),
            seq: 0,
            session: t.session.clone(),
            at_ms: now_ms,
            command,
            // Empty: the process was gone before it could be read.
            directory: self.processes.directory(pid).map_or_else(String::new, |d| cut(d, MAX_DIRECTORY).0),
            account,
            typed,
            truncated,
            skipped,
        })
    }
}

#[cfg(test)]
mod tests;
