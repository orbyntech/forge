//! Forge-managed SFTP gateway.
//!
//! Forge terminates SSH itself and offers only the `sftp` subsystem: no
//! shell, command execution, port forwarding or agent forwarding. Users log
//! in with a temporary access grant (user name = grant id, password = its
//! token). Every SFTP request becomes a file-service operation run as the
//! grant, so it gets the same root resolution, Cedar checks (as the grant's
//! creator), protected-path policy, node confinement and audit as the
//! console. Sessions close when their grant expires, is revoked, has its
//! password reset or loses access they may be using.

mod host_key;
mod limits;
mod server;
mod sftp;
mod ssh_session;

#[cfg(test)]
mod tests;

pub use host_key::*;
pub use server::*;
