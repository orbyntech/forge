//! Typed names stored and sent as strings: each keeps its stored and
//! serialised name, pinned by a test.

mod approval;
mod installation;
mod instance;
mod job_step;
mod runtime;

pub use approval::*;
pub use installation::*;
pub use instance::*;
pub use job_step::*;
pub use runtime::*;

#[cfg(test)]
mod tests;
