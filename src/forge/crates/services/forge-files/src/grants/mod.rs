//! Temporary SFTP access grants: issue, list, revoke, authenticate.
//!
//! A grant is issued by a signed-in user with a recent MFA check, for roots
//! and operations that user holds right now. The token is random, shown once
//! and stored only as a SHA-256 hash. Every operation made with the grant
//! re-reads it (revocation and expiry take effect at once) and is authorized
//! as its creator, so losing a role removes the access too.

mod manage;
mod owner_gone;
mod policy;
mod session;
mod types;

#[cfg(test)]
mod tests;

pub use policy::{grant_diff, ip_allowed, narrows, widens};
pub use types::{GrantChanges, IssuedGrant, NewGrant};
