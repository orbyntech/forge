//! Typed names stored and sent as strings: each keeps its stored and
//! serialised name, pinned by a test.

mod approval;
mod deploy_slot;
mod installation;
mod instance;
mod job_step;
mod project_color;
mod runtime;
mod stack_job;
mod stack_node;

pub use approval::*;
pub use deploy_slot::*;
pub use installation::*;
pub use instance::*;
pub use job_step::*;
pub use project_color::*;
pub use runtime::*;
pub use stack_job::*;
pub use stack_node::*;

#[cfg(test)]
mod tests;
