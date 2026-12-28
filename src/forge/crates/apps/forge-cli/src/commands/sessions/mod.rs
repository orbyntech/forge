//! `forge nodes terminal|exec` and `forge sessions` (issue #5, D-075).
//!
//! Both open a WebSocket to the server's SSH broker with the bearer token in
//! the `Authorization` header (never in the URL), over rustls with the
//! system's root certificates (plus the context's CA file). The server
//! checks `terminal.open` (MFA), signs a five-minute certificate for the
//! login and relays bytes; the CLI never sees an SSH key.

/// Keys that belong together, sent together (Windows console input).
#[cfg_attr(not(windows), allow(dead_code, reason = "used only on Windows"))]
mod burst;
mod exec;
mod exec_run;
mod exec_tty;
mod gate;
mod history;
/// Key events → the bytes an xterm sends (Windows console input).
#[cfg_attr(not(windows), allow(dead_code, reason = "the key mapping is used only on Windows"))]
mod keys;
mod manage;
mod replay;
mod session;
mod terminal;
mod tty;
mod unfinished;

pub use exec::*;
pub use history::{ExecHistoryArgs, exec_history};
pub use manage::*;
pub use terminal::*;
