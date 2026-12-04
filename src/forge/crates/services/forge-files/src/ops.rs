//! Audit names and Cedar actions for each file operation.

use forge_core::files::FileOp;
use forge_core::{Action, audit_actions};

/// The audit action name of an operation.
pub(crate) fn audit_name(op: &FileOp) -> &'static str {
    match op {
        FileOp::List { .. } => audit_actions::FILE_LIST,
        FileOp::Stat { .. } => audit_actions::FILE_STAT,
        FileOp::Read { .. } => audit_actions::FILE_READ,
        FileOp::Hash { .. } => audit_actions::FILE_HASH,
        FileOp::Mkdir { .. } => audit_actions::FILE_MKDIR,
        FileOp::UploadChunk { .. } | FileOp::UploadStatus { .. } => audit_actions::FILE_UPLOAD_CHUNK,
        FileOp::UploadCommit { .. } => audit_actions::FILE_UPLOAD,
        FileOp::UploadAbort { .. } => audit_actions::FILE_UPLOAD_ABORT,
        FileOp::Rename { .. } => audit_actions::FILE_MOVE,
        FileOp::Copy { .. } => audit_actions::FILE_COPY,
        FileOp::Delete { permanent: true, .. } => audit_actions::FILE_DELETE_PERMANENT,
        FileOp::Delete { .. } => audit_actions::FILE_DELETE,
        FileOp::TrashList { .. } => audit_actions::FILE_TRASH_LIST,
        FileOp::TrashRestore { .. } => audit_actions::FILE_TRASH_RESTORE,
        FileOp::TrashPurge { .. } => audit_actions::FILE_TRASH_PURGE,
        FileOp::Revisions { .. } | FileOp::RevisionRead { .. } => audit_actions::FILE_REVISION_READ,
        FileOp::Search { .. } => audit_actions::FILE_SEARCH,
        FileOp::SetPermissions { .. } => audit_actions::FILE_CHMOD,
        FileOp::SetOwner { .. } => audit_actions::FILE_CHOWN,
        FileOp::Acl { .. } => audit_actions::FILE_ACL,
        FileOp::Compress { dest: None, .. } => audit_actions::FILE_ARCHIVE,
        FileOp::Compress { .. } => audit_actions::FILE_COMPRESS,
        FileOp::Extract { .. } => audit_actions::FILE_EXTRACT,
        FileOp::TempRead { .. } => audit_actions::FILE_ARCHIVE_READ,
        FileOp::TempDelete { .. } => audit_actions::FILE_ARCHIVE_DELETE,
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
