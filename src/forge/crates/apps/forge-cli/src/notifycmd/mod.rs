//! `forge alerts channels | policies | deliveries`: alarm notifications
//! (#11, D-110).
//!
//! A channel is where a message goes, a policy says which alarms notify
//! which channels, a delivery is one message with its attempts. `update`
//! reads the stored object and changes only what the flags name (the server
//! replaces the whole object on `PUT`). A channel's URL usually carries a
//! token: it is read from a file or stdin, never from the command line, and
//! never printed. An email channel's SMTP password is handled the same way
//! (D-113).

mod bodies;
mod commands;
mod lookups;
mod run;
mod url;
mod views;
mod vocab;

#[cfg(test)]
mod tests;

pub use bodies::*;
pub use commands::*;
pub(crate) use lookups::*;
pub use run::*;
pub use url::*;
pub use views::*;
pub use vocab::*;
