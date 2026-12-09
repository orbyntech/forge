//! `forge alerts silences …`: silences and maintenance windows (#11, D-112).
//!
//! A silence holds back the notifications of the alarms it matches for a
//! bounded time; one that starts later is a maintenance window. What it
//! matches is fixed at creation: afterwards it can only be extended or
//! ended early.

mod bodies;
mod commands;
mod parse;
mod run;
mod views;

#[cfg(test)]
mod tests;

pub use commands::*;
pub use parse::*;
pub use run::*;
