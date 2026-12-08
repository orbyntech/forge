//! `forge access catalog|profiles|assignments|groups|effective` and `forge service-accounts`
//! (D-086): access profiles, their assignments and service accounts. Every
//! command calls the same API as the console; the server authorizes, asks
//! for MFA and audits.

mod groups;
mod lookups;
mod profiles;
mod service_accounts;

#[cfg(test)]
mod tests;

pub use groups::*;
use lookups::*;
pub use profiles::*;
pub use service_accounts::*;
