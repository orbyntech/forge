//! The command line: clap definitions, connection set-up, dispatch and exit.

mod args;
mod dispatch;
mod exit;
mod target;

#[cfg(test)]
mod tests;

pub use args::*;
pub(crate) use dispatch::*;
pub use exit::*;
pub use target::*;
