//! The terminals people open through Forge and the commands they run there
//! (D-325).
//!
//! The server reports each terminal as it opens and ends ([`CommandLog`]);
//! the nodes report the commands, with secrets masked already. A command is
//! kept only when its terminal was opened on the node that reports it: a
//! node cannot add to another node's record. The alert rules hear of both
//! through `TerminalWatcher`.
//!
//! What the log keeps is sensitive all the same: reading it needs
//! `remote.history`, and it is deleted after a set number of days.

mod places;
pub mod recordings;
mod service;

pub use places::Places;
pub use service::{CommandLog, HASHED_INPUT, NewTerminal, Placing, Reported, sent};
