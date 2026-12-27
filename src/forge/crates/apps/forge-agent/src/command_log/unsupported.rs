//! The command log where the kernel reports no process events: always empty.

use forge_proto::messages::SessionCommand;

/// Records nothing on this system.
#[derive(Debug, Clone, Default)]
pub struct CommandLog {}

impl CommandLog {
    /// Whether commands are recorded on this node: never.
    #[must_use]
    pub fn active(&self) -> bool {
        false
    }

    /// No commands.
    #[must_use]
    pub fn after(&self, _run: &str, _after: u64) -> Vec<SessionCommand> {
        Vec::new()
    }

    /// Does nothing.
    #[cfg(unix)]
    pub(crate) fn follow_exec(&self, _: &std::path::Path, _: &str, _: &str) -> std::future::Ready<()> {
        std::future::ready(())
    }
}
