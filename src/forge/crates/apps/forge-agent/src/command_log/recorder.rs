//! Records commands in the helper and hands them to the agent.

use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use forge_proto::messages::SessionCommand;

use super::buffer::Buffer;
#[cfg(target_os = "linux")]
use super::{
    events::{ProcEvent, ProcEvents},
    procfs::ProcFs,
    tracker::Tracker,
};

/// How often, and how far apart, Docker is asked for a shell's process.
#[cfg(target_os = "linux")]
const PROCESS_TRIES: u32 = 40;
#[cfg(target_os = "linux")]
const PROCESS_WAIT: std::time::Duration = std::time::Duration::from_millis(50);

/// The process of a Docker exec, once it has one.
#[cfg(target_os = "linux")]
async fn exec_process(docker: &Path, exec: &str) -> Option<u32> {
    let path = format!("/exec/{exec}/json");
    let (_, body) = crate::docker::call_at(docker, "GET", &path, None, std::time::Duration::from_secs(5)).await.ok()?;
    let answer: serde_json::Value = serde_json::from_slice(&body).ok()?;

    u32::try_from(answer["Pid"].as_u64()?).ok().filter(|p| *p > 0)
}

#[derive(Debug)]
struct State {
    #[cfg(target_os = "linux")]
    tracker: Tracker<ProcFs>,
    buffer: Buffer,
    /// Whether the kernel reports process events.
    active: bool,
}

/// The node's command log; clones share it.
#[derive(Debug, Clone)]
pub struct CommandLog(Arc<Mutex<State>>);

impl Default for CommandLog {
    fn default() -> Self {
        let run = hex::encode(forge_secrets::crypto::random_bytes::<8>());

        Self(Arc::new(Mutex::new(State {
            #[cfg(target_os = "linux")]
            tracker: Tracker::new(ProcFs),
            buffer: Buffer::new(run),
            active: false,
        })))
    }
}

impl CommandLog {
    fn with<T>(&self, f: impl FnOnce(&mut State) -> T) -> T {
        f(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    /// Whether commands are recorded on this node.
    #[must_use]
    pub fn active(&self) -> bool {
        self.with(|s| s.active)
    }

    /// The next commands to deliver, once those up to `after` of `run` were.
    #[must_use]
    pub fn after(&self, run: &str, after: u64) -> Vec<SessionCommand> {
        self.with(|s| s.buffer.after(run, after))
    }

    /// Starts recording on a thread of its own. A node that cannot (no
    /// root, an unusual kernel) goes on without a command log.
    #[cfg(target_os = "linux")]
    pub fn start(&self) {
        let events = match ProcEvents::listen() {
            Ok(e) => e,
            Err(e) => return eprintln!("forge-agent-helper: terminal commands are not recorded: {e}"),
        };

        self.with(|s| s.active = true);
        let log = self.clone();
        let run = move || {
            let why = log.record(&events);
            log.with(|s| s.active = false);
            eprintln!("forge-agent-helper: terminal commands are no longer recorded: {why}");
        };

        if let Err(e) = std::thread::Builder::new().name("command-log".into()).spawn(run) {
            self.with(|s| s.active = false);
            eprintln!("forge-agent-helper: terminal commands are not recorded: {e}");
        }
    }

    /// Reads events until that fails; returns why.
    #[cfg(target_os = "linux")]
    fn record(&self, events: &ProcEvents) -> std::io::Error {
        loop {
            let event = match events.next() {
                Ok(e) => e,
                Err(e) => return e,
            };

            self.with(|s| match event {
                ProcEvent::Fork { parent, child } => s.tracker.forked(parent, child),
                ProcEvent::Exit { pid } => s.tracker.exited(pid),
                ProcEvent::Lost => s.tracker.catch_up(),
                ProcEvent::Exec { pid } => {
                    if let Some(c) = s.tracker.executed(pid, crate::tunnel::now_ms()) {
                        s.buffer.push(c);
                    }
                }
            });
        }
    }

    /// Follows the shell of a Docker exec for `session`. Docker knows the
    /// shell's process on the node.
    #[cfg(target_os = "linux")]
    pub(crate) async fn follow_exec(&self, docker: &Path, exec: &str, session: &str) {
        if !self.active() {
            return;
        }

        // Docker answers the start before the shell has its process.
        for _ in 0..PROCESS_TRIES {
            if let Some(pid) = exec_process(docker, exec).await {
                return self.with(|s| s.tracker.follow_container(session, pid));
            }

            tokio::time::sleep(PROCESS_WAIT).await;
        }

        eprintln!("forge-agent-helper: the commands of a container shell are not recorded: no process");
    }

    #[cfg(not(target_os = "linux"))]
    pub(crate) fn follow_exec(&self, _: &Path, _: &str, _: &str) -> std::future::Ready<()> {
        std::future::ready(())
    }
}
