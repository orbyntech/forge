//! The protected-path checks every operation passes before anything opens.

use forge_core::files::{
    FileOp, FilePath, NodeOs, RootSpec, protected_reason, protected_within, read_only_reason, read_only_within,
};

use super::{FilesError, FilesResult, OS};

/// Inside a container the container's own system paths are protected.
fn policy_os(root: &RootSpec) -> NodeOs {
    if matches!(root, RootSpec::Container { .. }) { NodeOs::Linux } else { OS }
}

/// The policy check for every path an operation touches.
pub(crate) fn protected(root: &RootSpec, path: &FilePath) -> FilesResult<()> {
    match protected_reason(policy_os(root), &root.full_path(path)) {
        Some(why) => Err(FilesError::Protected { why: why.to_string() }),
        None => Ok(()),
    }
}

/// The check for a path something is written to: system folders are read
/// but never changed (D-332).
pub(crate) fn writable(root: &RootSpec, path: &FilePath) -> FilesResult<()> {
    protected(root, path)?;

    match read_only_reason(root, policy_os(root), path) {
        Some(why) => Err(FilesError::SystemFolder { why }),
        None => Ok(()),
    }
}

/// [`writable`] for a path replaced as a whole.
pub(crate) fn writable_tree(root: &RootSpec, path: &FilePath) -> FilesResult<()> {
    protected_tree(root, path)?;

    match read_only_within(root, policy_os(root), path) {
        Some(why) => Err(FilesError::SystemFolder { why }),
        None => Ok(()),
    }
}

/// [`writable`] for everything `op` writes, moves or removes.
pub(crate) fn writes_allowed(op: &FileOp) -> FilesResult<()> {
    match op.read_only_target(policy_os(op.root())) {
        Some(why) => Err(FilesError::SystemFolder { why }),
        None => Ok(()),
    }
}

/// The check for a path moved, replaced or removed as a whole: nothing
/// protected may lie below it either.
pub(crate) fn protected_tree(root: &RootSpec, path: &FilePath) -> FilesResult<()> {
    protected(root, path)?;

    match protected_within(policy_os(root), &root.full_path(path)) {
        Some(why) => Err(FilesError::ProtectedWithin { why: why.to_string() }),
        None => Ok(()),
    }
}

/// The error for a path on the way that exists but is no folder (a link
/// included: links are never followed).
pub(super) fn not_a_folder(p: &FilePath) -> FilesError {
    FilesError::LinkOrNotFolder { path: p.to_string() }
}
