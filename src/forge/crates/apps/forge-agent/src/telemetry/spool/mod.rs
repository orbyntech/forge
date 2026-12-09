//! The node's analytics spool (D-142).
//!
//! Application log requests, container output and minute samples are
//! appended as NDJSON rows to one in-memory write buffer. The buffer is
//! sealed when it reaches its size or age limit: compressed with zstd
//! (level 1 to 3) into `<stem>.ndjson.zst.tmp`, fsynced, and renamed to
//! `<stem>.ndjson.zst.ready`. The uploader sends ready files oldest first,
//! one at a time; once the worker acknowledges a file it is renamed to
//! `.acked` and deleted. On start, [`Spool::open`] removes `.tmp` files (a
//! crash before the rename: they may be partial), deletes `.acked` files
//! and drops ready files past their maximum age.
//!
//! Hard limits: a byte cap over ready files plus the buffer, a floor of
//! free disk, and a maximum age. When sealing would pass the cap, the
//! oldest ready files are dropped and counted; the local listener answers
//! 429 instead of appending while the spool is full ([`Spool::accepting`]).
//! Memory is fixed: one write buffer of at most the seal size (plus one
//! row), and the uploader reads one file at a time. The agent never parses
//! the rows it writes.

mod append;
mod files;
mod limits;
mod open;
mod state;

pub use append::*;
pub use limits::*;
pub use state::*;

#[cfg(test)]
mod tests;
