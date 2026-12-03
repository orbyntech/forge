//! Administration and remaining console areas for `forge` (issue #5, phase 4):
//! approvals, people and access, API keys, connectors, settings, tenancy,
//! sites and certificates, the vault, system
//! update, packages and telemetry. Every command calls the same API as the
//! console; the server authorizes, asks for MFA and audits.

mod access;
mod api_keys;
mod approvals;
mod clusters;
mod helpers;
mod node_extra;
mod packages;
mod settings;
mod sites;
mod system;
mod telemetry;
mod vault;

#[cfg(test)]
mod tests;

pub use access::*;
pub use api_keys::*;
pub use approvals::*;
pub use clusters::*;
pub(crate) use helpers::*;
pub use node_extra::*;
pub use packages::*;
pub use settings::*;
pub use sites::*;
pub use system::*;
pub use telemetry::*;
pub use vault::*;
