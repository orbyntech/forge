//! `forge nodes terminal|exec` and `forge sessions` (issue #5, D-075).
//!
//! Both open a WebSocket to the server's SSH broker with the bearer token in
//! the `Authorization` header (never in the URL), over rustls with the
//! system's root certificates (plus the context's CA file). The server
//! checks `terminal.open` (MFA), signs a five-minute certificate for the
//! login and relays bytes; the CLI never sees an SSH key.

mod exec;
/// Key events → the bytes an xterm sends (Windows console input).
#[cfg_attr(not(windows), allow(dead_code, reason = "the key mapping is used only on Windows"))]
mod keys;
mod session;
mod sessions;
mod terminal;
mod tty;
mod ws;

pub use exec::*;
pub use sessions::*;
pub use terminal::*;
pub(crate) use ws::{Ws, ws_connect};
