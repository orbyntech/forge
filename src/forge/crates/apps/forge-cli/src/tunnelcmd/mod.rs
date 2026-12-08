//! `forge tunnel open|list|close|ports|grants` (#35, D-091, D-100): forward
//! a local port to a service, a database or SSH on a node, like `ssh -L`,
//! through the control plane. The API port is the only way in.
//!
//! Targets are resolved against the server's service-port catalogue
//! (`GET /api/v1/service-ports`): a service, a stack service, a
//! database package or a node's SSH endpoint. A raw `--node --port` is the
//! administrators' exception. `open` listens on `--bind:<local port>`,
//! registers the tunnel, and holds its control WebSocket until Ctrl-C or
//! until the server closes it. Each accepted TCP connection gets its own
//! WebSocket to the server, which relays it to the port on the node.
//!
//! With `--direct` (#35 phase 2) each accepted connection instead gets a
//! one-minute SSH certificate from the server and goes straight to the
//! node's SSH endpoint (host key pinned), forwarding only to the tunnel's
//! destination. The control WebSocket still holds the tunnel, and its end
//! ends every direct connection.
//!
//! The local port a target got is remembered in the context file
//! (`Context::tunnel_ports`), so the same service lands on the same local
//! port next time.

mod commands;
mod grants;
mod open;
mod ports;
mod relay;
mod resolve;
mod run;
mod views;

#[cfg(test)]
mod tests;

pub use commands::*;
use grants::*;
use open::*;
use ports::*;
use relay::*;
use resolve::*;
pub use run::*;
pub(crate) use views::*;
