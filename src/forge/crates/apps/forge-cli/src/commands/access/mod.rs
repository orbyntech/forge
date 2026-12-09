//! `forge access catalog|profiles|assignments|groups|effective` (D-086):
//! access profiles and their assignments (the rest of the group is still in
//! `admincmd::access`). Every command calls the same API as the console; the
//! server authorizes, asks for MFA and audits.

mod groups;
mod lookups;
mod profiles;

#[cfg(test)]
mod tests;

pub use groups::*;
use lookups::*;
pub use profiles::*;
