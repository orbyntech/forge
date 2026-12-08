//! The commands the server builds for an `agent.command` job (A2). The
//! types live in `forge_catalog::node_command`; their tests stay here, next
//! to the job that reads them.

pub use forge_catalog::node_command::{NodeCommand, SiteCommand};

#[cfg(test)]
mod tests;
