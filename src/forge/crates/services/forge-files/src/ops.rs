//! Audit names and Cedar actions for each file operation.

use forge_core::Action;
use forge_core::files::FileOp;

/// The audit action name of an operation.
pub(crate) fn audit_name(op: &FileOp) -> &'static str {
    match op {
        FileOp::List { .. } => "file.list",
        FileOp::Stat { .. } => "file.stat",
        FileOp::Read { .. } => "file.read",
        FileOp::Hash { .. } => "file.hash",
        FileOp::Mkdir { .. } => "file.mkdir",
        FileOp::UploadChunk { .. } | FileOp::UploadStatus { .. } => "file.upload.chunk",
        FileOp::UploadCommit { .. } => "file.upload",
        FileOp::UploadAbort { .. } => "file.upload.abort",
        FileOp::Rename { .. } => "file.move",
        FileOp::Copy { .. } => "file.copy",
        FileOp::Delete { permanent: true, .. } => "file.delete.permanent",
        FileOp::Delete { .. } => "file.delete",
        FileOp::TrashList { .. } => "file.trash.list",
        FileOp::TrashRestore { .. } => "file.trash.restore",
        FileOp::TrashPurge { .. } => "file.trash.purge",
        FileOp::Revisions { .. } | FileOp::RevisionRead { .. } => "file.revision.read",
        FileOp::Search { .. } => "file.search",
        FileOp::SetPermissions { .. } => "file.chmod",
        FileOp::SetOwner { .. } => "file.chown",
        FileOp::Acl { .. } => "file.acl",
        FileOp::Compress { dest: None, .. } => "file.archive",
        FileOp::Compress { .. } => "file.compress",
        FileOp::Extract { .. } => "file.extract",
        FileOp::TempRead { .. } => "file.archive.read",
        FileOp::TempDelete { .. } => "file.archive.delete",
    }
}

/// Cedar actions an operation needs on the server (besides `file.node`
/// for the whole-node root). Copies need read and write; moves need write
/// and delete, as the source disappears.
#[must_use]
pub fn actions_for(op: &FileOp) -> Vec<Action> {
    match op {
        FileOp::List { .. }
        | FileOp::Stat { .. }
        | FileOp::Read { .. }
        | FileOp::Hash { .. }
        | FileOp::Search { .. }
        | FileOp::TrashList { .. }
        | FileOp::Revisions { .. }
        | FileOp::RevisionRead { .. } => vec![Action::FileRead],
        FileOp::Mkdir { .. }
        | FileOp::UploadChunk { .. }
        | FileOp::UploadStatus { .. }
        | FileOp::UploadCommit { .. }
        | FileOp::UploadAbort { .. }
        | FileOp::TrashRestore { .. } => vec![Action::FileRead, Action::FileWrite],
        FileOp::Copy { .. } => vec![Action::FileRead, Action::FileWrite],
        FileOp::Rename { .. } => vec![Action::FileRead, Action::FileWrite, Action::FileDelete],
        FileOp::Delete { .. } | FileOp::TrashPurge { .. } => vec![Action::FileRead, Action::FileDelete],
        // Ownership and permission bits are administration (MFA by guardrail).
        FileOp::SetPermissions { .. } | FileOp::SetOwner { .. } => vec![Action::FileRead, Action::FileAdmin],
        FileOp::Acl { .. } | FileOp::TempRead { .. } | FileOp::TempDelete { .. } => vec![Action::FileRead],
        FileOp::Compress { dest: None, .. } => vec![Action::FileRead],
        // Replacing a folder deletes its old content.
        FileOp::Extract { replace: true, .. } => vec![Action::FileRead, Action::FileWrite, Action::FileDelete],
        FileOp::Compress { .. } | FileOp::Extract { .. } => vec![Action::FileRead, Action::FileWrite],
    }
}
