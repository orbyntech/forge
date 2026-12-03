//! File explorer service: the one place that decides what a caller may do
//! with files on a node. The HTTP API and the SFTP gateway both go through
//! it, so they share root resolution, authorization, the protected-path
//! policy, upload ownership and audit.
//!
//! The node enforces root confinement and the protected-path policy again
//! where the files live; this service never relies on that alone.

mod actor;
mod error;
mod grants;
mod limits;
mod ops;
mod service;
mod util;
mod view;

pub use actor::Actor;
pub use error::{FileError, FileResult, node_error};
pub use grants::{GrantChanges, IssuedGrant, NewGrant, grant_diff, ip_allowed, narrows, widens};
pub use limits::{ARCHIVE_TTL_MS, MAX_UPLOAD_BYTES, UPLOAD_TTL_MS};
pub use ops::actions_for;
pub use service::{FileService, UPLOAD_PARALLEL};
pub use util::new_root_id;
pub use view::{Audit, Permissions, RootView};

pub(crate) use ops::audit_name;
pub(crate) use service::{GATE_WAIT, MAX_WAITING_BYTES, SearchSlot, UploadGate, Waiting};
pub(crate) use util::{b64, decode_b64, random_hex};
pub(crate) use view::Resolved;

#[cfg(test)]
mod tests;
