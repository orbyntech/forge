//! The protected-path checks every operation passes before anything opens.

use forge_core::files::{FilePath, NodeOs, RootSpec, protected_reason, protected_within};

use crate::error::{AgentError, AgentResult};

use super::OS;

/// Inside a container the container's own system paths are protected.
fn policy_os(root: &RootSpec) -> NodeOs {
    if matches!(root, RootSpec::Container { .. }) { NodeOs::Linux } else { OS }
}

/// The policy check for every path an operation touches.
pub(crate) fn protected(root: &RootSpec, path: &FilePath) -> AgentResult<()> {
    match protected_reason(policy_os(root), &root.full_path(path)) {
        Some(why) => Err(AgentError::denied(format!("protected path ({why})"))),
        None => Ok(()),
    }
}

/// The check for a path moved, replaced or removed as a whole: nothing
/// protected may lie below it either.
pub(crate) fn protected_tree(root: &RootSpec, path: &FilePath) -> AgentResult<()> {
    protected(root, path)?;

    match protected_within(policy_os(root), &root.full_path(path)) {
        Some(why) => Err(AgentError::denied(format!("protected path (it contains protected files: {why})"))),
        None => Ok(()),
    }
}

/// The error for a path on the way that exists but is no folder (a link
/// included: links are never followed).
pub(super) fn not_a_folder(p: &FilePath) -> AgentError {
    AgentError::invalid(format!("`{p}` is a link or not a folder; Forge does not follow links"))
}
