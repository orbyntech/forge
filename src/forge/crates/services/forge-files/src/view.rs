//! What the service returns about roots and permissions.

use forge_core::files::{RootKind, RootSpec};
use serde::Serialize;

/// Effective permissions on one root, for the console.
#[derive(Debug, Clone, Serialize)]
pub struct Permissions {
    pub read: bool,
    pub write: bool,
    pub delete: bool,
    pub admin: bool,
}

/// A root the caller may open.
#[derive(Debug, Clone, Serialize)]
pub struct RootView {
    pub id: String,
    pub kind: RootKind,
    pub label: String,
    /// Where the root starts, as a public path (`/` for the node root).
    pub base: String,
    pub read_only: bool,
    pub permissions: Permissions,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub service_id: Option<String>,
}

/// A resolved root.
#[derive(Debug, Clone)]
pub(crate) struct Resolved {
    pub(crate) id: String,
    pub(crate) spec: RootSpec,
    pub(crate) read_only: bool,
}

/// Whether to record an audit event for a call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Audit {
    Record,
    /// The caller records one event for a series (download chunks).
    Skip,
}
