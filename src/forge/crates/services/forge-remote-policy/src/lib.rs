//! What a person may do on a node through Orbyn Forge.
//!
//! `terminal.open` (Cedar) says who may connect to a node. This crate
//! narrows it: which accounts ([`LoginPolicy`], D-333). It never gives
//! access on its own. Authorization and audit stay with the caller.

mod directory;
mod logins;

pub use directory::{Directory, Names};
pub use logins::{Login, LoginAccess, LoginPolicy, LoginPorts, Refused};
