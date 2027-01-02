//! `forge alerts`: alert rules and alarms, their templates, notification
//! channels, policies and deliveries, and silences.

mod coverage;
pub(crate) mod notify;
mod run;
pub(crate) mod silences;
mod templates;

pub use run::*;
