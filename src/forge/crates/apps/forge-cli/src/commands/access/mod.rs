//! `forge access`: role bindings, and (D-086) access profiles, their
//! assignments, groups and effective access. Every command calls the same API
//! as the console; the server authorizes, asks for MFA and audits.

mod groups;
mod lookups;
mod profiles;
mod run;

#[cfg(test)]
mod tests;

pub use groups::*;
use lookups::*;
pub use profiles::*;
pub use run::*;
