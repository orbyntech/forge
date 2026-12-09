//! [`OpError`]: the conditions of the operations themselves (listing,
//! reading, folders, copies, uploads, trash, revisions, searches and the
//! entry points), as the agent reported them before the feature had its own
//! type.

use std::io;

use crate::error::AgentError;

/// A refused or failed file operation, before or after it reached the
/// node's filesystem.
#[derive(Debug, thiserror::Error)]
pub(crate) enum OpError {
    /// The operation is not valid (`FileOp::validate`, the app-root check).
    #[error("{0}")]
    Rejected(String),
    /// A read named a version the file no longer has.
    #[error("source changed: the file was modified or replaced")]
    VersionChanged,
    /// Permissions on a root that has none to change.
    #[error("permissions can be changed on Linux node and directory roots only")]
    PermissionsNeedLinux,
    /// Owners on a root that has none to change.
    #[error("owners can be changed on Linux node and directory roots only")]
    OwnersNeedLinux,
    /// A listing of a link.
    #[error("`{path}` is a link; Forge does not follow links")]
    ListedLink { path: String },
    /// A listing or search of something that is no folder.
    #[error("`{path}` is not a directory")]
    NotADirectory { path: String },
    /// A read of something that is no regular file; `name` is its last
    /// component.
    #[error("`{name}` is not a regular file")]
    NotARegularFile { name: String },
    /// A hard link to a protected file.
    #[error("protected path (hard link to a protected file)")]
    ProtectedHardLink,
    /// `dir` itself is missing (`what` names its role).
    #[error("{what} {dir} does not exist")]
    FolderMissing { what: &'static str, dir: String },
    /// A folder above `dir` is missing.
    #[error("{what} {dir} does not exist (its parent folder {parent} is missing)")]
    FolderParentMissing { what: &'static str, dir: String, parent: String },
    /// `dir` could not be checked.
    #[error("{what} {dir} is not available")]
    FolderUnavailable { what: &'static str, dir: String },
    /// A new folder's parent is missing and `parents` was not asked.
    #[error("parent folder {parent} does not exist; create it first or use `parents`")]
    ParentMissing { parent: String },
    /// The new folder exists.
    #[error("`{path}` already exists")]
    AlreadyExists { path: String },
    /// A permanent delete met the entry cap.
    #[error("too many entries to delete at once")]
    TooManyToDelete,
    /// A copy's source is no regular file.
    #[error("not a regular file")]
    NotAFile,
    /// A copy does not fit on the destination.
    #[error("not enough free space at the destination")]
    NoSpaceAtDestination,
    /// A copy met the entry or byte cap.
    #[error("too large to copy at once (limit: 10,000 entries or 1 GiB)")]
    TooLargeToCopy,
    /// The path lock set was poisoned by a panic.
    #[error("lock poisoned")]
    LockPoisoned,
    /// Another change to the same path holds its lock.
    #[error("another change to this path is in progress; try again")]
    PathBusy,
    /// An upload chunk is not base64.
    #[error("chunk is not valid base64")]
    BadChunk,
    /// The upload's partial file is gone.
    #[error("the upload was not started or has expired")]
    UploadGone,
    /// A chunk does not continue where the partial file ends.
    #[error("upload is at byte {have}, not {offset}; resume from there")]
    UploadOffset { have: u64, offset: u64 },
    /// A commit before every byte arrived.
    #[error("upload incomplete: {have} of {size} bytes received")]
    UploadIncomplete { have: u64, size: u64 },
    /// The uploaded bytes do not have the declared SHA-256.
    #[error("checksum mismatch: the uploaded bytes differ from the source")]
    ChecksumMismatch,
    /// The upload's destination is no regular file.
    #[error("`{path}` exists and is not a regular file")]
    ExistsNotAFile { path: String },
    /// The file to replace changed since the client opened it.
    #[error("source changed: the file was modified since you opened it")]
    ChangedSinceOpened,
    /// The file to replace was deleted since the client opened it.
    #[error("source changed: the file was deleted since you opened it")]
    DeletedSinceOpened,
    /// The destination appeared between the check and the rename.
    #[error("the destination was created by someone else meanwhile")]
    CreatedMeanwhile,
    /// Container roots delete permanently.
    #[error("containers have no trash; delete permanently instead")]
    NoTrashInContainers,
    /// A cross-filesystem move to the trash over the copy cap.
    #[error("too large to move to the trash from this filesystem; delete permanently instead")]
    TooLargeForTrash,
    /// No trash entry with that id for this root.
    #[error("that trash entry does not exist for this root")]
    NoSuchTrashEntry,
    /// The restored entry's folder is gone.
    #[error("the original folder no longer exists; recreate it first")]
    OriginalFolderGone,
    /// Something exists where the entry is restored.
    #[error("something now exists at the original path")]
    RestoreTargetExists,
    /// No revision with that name for the file.
    #[error("that revision does not exist")]
    NoSuchRevision,
    /// The search's content pattern does not compile.
    #[error("invalid pattern: {0}")]
    BadPattern(regex::Error),
    /// The search slots are taken.
    #[error("the node is busy with other searches; try again shortly")]
    SearchesBusy,
    /// The search thread did not start.
    #[error("cannot start the search: {0}")]
    SearchStart(io::Error),
    /// The search thread ended without an answer.
    #[error("the search stopped unexpectedly")]
    SearchStopped,
    /// The blocking task running the operation panicked.
    #[error("file operation panicked")]
    Panicked,
    /// App roots need a Linux node.
    #[cfg(not(target_os = "linux"))]
    #[error("app roots need a Linux node")]
    AppRootsNeedLinux,
    /// Container roots need a Linux node.
    #[cfg(not(unix))]
    #[error("container files are not supported on Windows nodes")]
    ContainersNeedLinux,
    /// Docker knows no container with that id.
    #[cfg(unix)]
    #[error("the container was not found")]
    ContainerNotFound,
    /// The id names another container now.
    #[cfg(unix)]
    #[error("the container was replaced; reopen it")]
    ContainerReplaced,
    /// The container is stopped.
    #[cfg(unix)]
    #[error("the container is not running; start it to browse its files")]
    ContainerStopped,
    /// Docker reports no process for the container.
    #[cfg(unix)]
    #[error("the container has no running process")]
    ContainerNoProcess,
    /// The container changed while the operation ran.
    #[error("the container was restarted or replaced during the operation; check the result and retry")]
    ContainerRestarted,
}

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<OpError> for AgentError {
    fn from(e: OpError) -> Self {
        use OpError as O;

        let text = e.to_string();

        match e {
            O::Rejected(_) | O::UploadIncomplete { .. } | O::ChecksumMismatch | O::TooLargeForTrash => {
                Self::Invalid(text)
            }
            O::ProtectedHardLink => Self::Denied(text),
            O::FolderMissing { .. }
            | O::FolderParentMissing { .. }
            | O::FolderUnavailable { .. }
            | O::ParentMissing { .. }
            | O::UploadGone
            | O::NoSuchTrashEntry
            | O::OriginalFolderGone
            | O::NoSuchRevision => Self::NotFound(text),
            #[cfg(unix)]
            O::ContainerNotFound => Self::NotFound(text),
            #[cfg(unix)]
            O::ContainerReplaced | O::ContainerStopped | O::ContainerNoProcess => Self::Failed(text),
            O::AlreadyExists { .. } | O::CreatedMeanwhile | O::RestoreTargetExists => Self::Exists(text),
            O::PathBusy | O::SearchesBusy => Self::Busy(text),
            #[cfg(not(target_os = "linux"))]
            O::AppRootsNeedLinux => Self::Unsupported(text),
            #[cfg(not(unix))]
            O::ContainersNeedLinux => Self::Unsupported(text),
            O::VersionChanged
            | O::PermissionsNeedLinux
            | O::OwnersNeedLinux
            | O::ListedLink { .. }
            | O::NotADirectory { .. }
            | O::NotARegularFile { .. }
            | O::TooManyToDelete
            | O::NotAFile
            | O::NoSpaceAtDestination
            | O::TooLargeToCopy
            | O::LockPoisoned
            | O::BadChunk
            | O::UploadOffset { .. }
            | O::ExistsNotAFile { .. }
            | O::ChangedSinceOpened
            | O::DeletedSinceOpened
            | O::NoTrashInContainers
            | O::BadPattern(_)
            | O::SearchStart(_)
            | O::SearchStopped
            | O::Panicked
            | O::ContainerRestarted => Self::Failed(text),
        }
    }
}
