//! What a person may do on a node through Orbyn Forge.
//!
//! `terminal.open` (Cedar) says who may connect to a node. This crate
//! narrows it: which accounts ([`LoginPolicy`], D-333), and which commands
//! need a reason or somebody's approval ([`rules::RulePolicy`],
//! [`Approvals`], D-336). It never gives access on its own. Authorization
//! and audit stay with the caller.

mod approvals;
pub mod commands;
mod directory;
mod extensions;
mod logins;
mod readable;
pub mod rules;

pub use approvals::{ApprovalPorts, Approvals, NewRequest, NotYours};
pub use directory::{Directory, Names};
pub use extensions::{extended, to_extend};
pub use logins::{Login, LoginAccess, LoginPolicy, LoginPorts, Refused};
pub use readable::{Readable, readable};
