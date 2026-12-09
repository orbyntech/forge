//! [`BackendError`]: the conditions the platform backends (`linux.rs`,
//! `windows.rs`) report, as the agent reported them before the feature had
//! its own type. Variants only one platform reports carry its `cfg`.

use std::io;

use crate::error::AgentError;

/// The system error a backend call returns: an errno on Unix, an I/O error
/// on Windows.
#[cfg(unix)]
pub(crate) type SysError = rustix::io::Errno;
/// The system error a backend call returns: an errno on Unix, an I/O error
/// on Windows.
#[cfg(windows)]
pub(crate) type SysError = io::Error;

/// A refused or failed call on the node's filesystem.
#[derive(Debug, thiserror::Error)]
pub(crate) enum BackendError {
    /// `what` (a path component or a role) does not exist.
    #[error("`{what}` was not found")]
    NotFoundAt { what: String },
    /// The system refused access to `what`.
    #[error("permission denied on `{what}`")]
    PermissionDenied { what: String },
    /// The disk or quota is full.
    #[error("the disk is full")]
    DiskFull,
    /// The filesystem is mounted read-only.
    #[error("the filesystem is read-only")]
    ReadOnly,
    /// A folder to remove still has entries.
    #[error("`{what}` is not empty")]
    NotEmpty { what: String },
    /// Any other system error on `what`.
    #[error("`{what}`: {source}")]
    Sys { what: String, source: SysError },
    /// A positional read failed.
    #[error("read failed: {0}")]
    ReadFailed(SysError),
    /// A positional write wrote nothing.
    #[error("write failed")]
    WriteFailed,
    /// Forge's private store (trash, revisions) could not be created.
    #[error("cannot create Forge's file store: {0}")]
    StoreCreate(io::Error),
    /// A component on the way is a link or no folder.
    #[cfg(unix)]
    #[error("`{what}` is a link or not a directory; Forge does not follow links")]
    LinkOrNotDir { what: String },
    /// A file call on a folder.
    #[cfg(unix)]
    #[error("`{what}` is a directory")]
    IsDirectory { what: String },
    /// The file is busy (a running program).
    #[cfg(unix)]
    #[error("`{what}` is busy")]
    BusyAt { what: String },
    /// App roots are opened by the app's file worker.
    #[cfg(unix)]
    #[error("an app root runs as the app's account, not here")]
    AppRootHere,
    /// A container root was opened without the container's process.
    #[cfg(unix)]
    #[error("container root without a process")]
    NoContainerProcess,
    /// A rename, removal or new entry named the root itself.
    #[cfg(unix)]
    #[error("cannot do that to the root itself")]
    TheRootItself,
    /// The last component is a link.
    #[cfg(unix)]
    #[error("`{name}` is a link; Forge does not follow links")]
    IsLink { name: String },
    /// Permissions change only on regular files and folders.
    #[cfg(unix)]
    #[error("`{name}` is not a regular file or folder")]
    NotFileOrFolder { name: String },
    /// A name with a character Windows does not allow.
    #[cfg(windows)]
    #[error("`{name}` contains a character Windows does not allow (alternate data streams are not supported)")]
    BadWindowsChar { name: String },
    /// A name ending with a dot or space.
    #[cfg(windows)]
    #[error("`{name}` ends with a dot or space")]
    TrailingDotOrSpace { name: String },
    /// An 8.3 short name, which could reach a protected path.
    #[cfg(windows)]
    #[error("protected path (`{name}` looks like an 8.3 short name; use the long name)")]
    ShortName { name: String },
    /// A reserved device name (`CON`, `COM1`, ...).
    #[cfg(windows)]
    #[error("`{name}` is a reserved device name")]
    ReservedName { name: String },
    /// The first component of a node-root path is no drive.
    #[cfg(windows)]
    #[error("`{name}` is not a drive; paths start with a drive such as /C:/")]
    NotADrive { name: String },
    /// An approved directory of `/`.
    #[cfg(windows)]
    #[error("an approved directory cannot be `/`")]
    ApprovedIsRoot,
    /// The approved directory is gone.
    #[cfg(windows)]
    #[error("the approved directory is missing")]
    ApprovedMissing,
    /// An operation on the node root itself, which lists drives only.
    #[cfg(windows)]
    #[error("the node root lists drives only")]
    DrivesOnly,
    /// A reparse point on the way.
    #[cfg(windows)]
    #[error("`{name}` is a link, junction or mount point; Forge does not follow them")]
    Reparse { name: String },
    /// A component on the way is no folder.
    #[cfg(windows)]
    #[error("`{name}` is not a directory")]
    NotAFolderOnTheWay { name: String },
    /// The open handle is a reparse point.
    #[cfg(windows)]
    #[error("the file is a link; Forge does not follow links")]
    FileIsLink,
    /// No such drive.
    #[cfg(windows)]
    #[error("drive `{drive}` was not found")]
    DriveNotFound { drive: String },
    /// Links are not copied on Windows.
    #[cfg(windows)]
    #[error("`{name}` is a link; copying links is not supported on Windows")]
    NoLinkCopies { name: String },
    /// Permissions do not change on Windows yet.
    #[cfg(windows)]
    #[error("changing permissions is not supported on Windows yet")]
    NoPermissionsYet,
    /// Owners do not change on Windows yet.
    #[cfg(windows)]
    #[error("changing owners is not supported on Windows yet")]
    NoOwnersYet,
    /// `icacls` did not start.
    #[cfg(windows)]
    #[error("cannot run icacls: {0}")]
    Icacls(io::Error),
    /// `icacls` failed.
    #[cfg(windows)]
    #[error("icacls could not read the ACL")]
    IcaclsFailed,
}

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<BackendError> for AgentError {
    fn from(e: BackendError) -> Self {
        use BackendError as B;

        let text = e.to_string();

        match e {
            B::NotFoundAt { .. } => Self::NotFound(text),
            B::PermissionDenied { .. } | B::ReadOnly => Self::Denied(text),
            B::NotEmpty { .. } => Self::Invalid(text),
            B::DiskFull | B::Sys { .. } | B::ReadFailed(_) | B::WriteFailed | B::StoreCreate(_) => Self::Failed(text),
            #[cfg(unix)]
            B::LinkOrNotDir { .. } | B::IsDirectory { .. } | B::IsLink { .. } => Self::Invalid(text),
            #[cfg(unix)]
            B::BusyAt { .. } => Self::Busy(text),
            #[cfg(unix)]
            B::AppRootHere | B::NoContainerProcess | B::TheRootItself | B::NotFileOrFolder { .. } => Self::Failed(text),
            #[cfg(windows)]
            B::BadWindowsChar { .. } | B::Reparse { .. } | B::NotAFolderOnTheWay { .. } | B::FileIsLink => {
                Self::Invalid(text)
            }
            #[cfg(windows)]
            B::ShortName { .. } => Self::Denied(text),
            #[cfg(windows)]
            B::ApprovedMissing | B::DriveNotFound { .. } => Self::NotFound(text),
            #[cfg(windows)]
            B::NoLinkCopies { .. } | B::NoPermissionsYet | B::NoOwnersYet => Self::Unsupported(text),
            #[cfg(windows)]
            B::TrailingDotOrSpace { .. }
            | B::ReservedName { .. }
            | B::NotADrive { .. }
            | B::ApprovedIsRoot
            | B::DrivesOnly
            | B::Icacls(_)
            | B::IcaclsFailed => Self::Failed(text),
        }
    }
}
