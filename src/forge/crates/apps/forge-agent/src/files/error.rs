//! The files feature's error type (refactor S14).
//!
//! Each variant names a condition the feature reports. Its text is the one
//! the agent sent before the feature had its own type, and
//! `From<FilesError> for AgentError` gives it the same kind it had then, so
//! the control plane, the helper socket and the CLI see no change. The
//! backends' branch-on conditions (`CrossDevice`, `DestinationExists`) are
//! variants too: callers match them to copy instead of renaming, or to keep
//! an existing destination.

use std::io;

use forge_core::files::ARCHIVE_MAX_ENTRIES;
use zip::result::ZipError;

pub(crate) use self::backend::BackendError;
pub(crate) use self::op::OpError;
#[cfg(target_os = "linux")]
pub(crate) use self::worker::AppWorkerError;
use crate::error::AgentError;

mod backend;
mod op;
#[cfg(target_os = "linux")]
mod worker;

/// A refused or failed file explorer operation on this node.
#[derive(Debug, thiserror::Error)]
pub(crate) enum FilesError {
    /// A rename across filesystems: the caller copies instead.
    #[error("the source and destination are on different filesystems")]
    CrossDevice,
    /// The destination of a rename or new folder exists.
    #[error("the destination already exists")]
    DestinationExists,
    /// The path or a parent is protected by the node's policy.
    #[error("protected path ({why})")]
    Protected { why: String },
    /// Something protected lies below a path moved, replaced or removed.
    #[error("protected path (it contains protected files: {why})")]
    ProtectedWithin { why: String },
    /// A system folder, which file operations only read.
    #[error("read-only system folder ({why}): change it in a terminal")]
    SystemFolder { why: &'static str },
    /// A path on the way exists but is a link or no folder.
    #[error("`{path}` is a link or not a folder; Forge does not follow links")]
    LinkOrNotFolder { path: String },
    /// An archive entry name is absolute, climbs out or is reserved
    /// (zip-slip); `entry` is the name as the archive gives it.
    #[error("unsafe archive entry `{entry}`: {why}")]
    UnsafeEntry { entry: String, why: String },
    /// The archive has more entries than the cap.
    #[error("the archive has more than {} entries", ARCHIVE_MAX_ENTRIES)]
    TooManyEntries,
    /// The archive expands beyond the size cap.
    #[error("the archive expands to more than 4 GiB")]
    ExpandsTooFar,
    /// The archive expands beyond the ratio cap.
    #[error("the archive expands more than 200 times its size (possible zip bomb)")]
    ZipBomb,
    /// One zip entry declares a ratio beyond the cap.
    #[error("entry `{name}` expands more than 200 times (possible zip bomb)")]
    EntryZipBomb { name: String },
    /// The archive's name has no known archive extension.
    #[error("unknown archive type")]
    UnknownArchiveType,
    /// The extraction's destination exists and `replace` was not asked.
    #[error("the destination already exists; choose a new folder or use `replace`")]
    ExtractDestinationExists,
    /// The extraction's destination exists and is no folder.
    #[error("`{dest}` exists and is not a folder")]
    DestinationNotAFolder { dest: String },
    /// The file does not open as a zip archive.
    #[error("not a valid zip archive: {0}")]
    NotAZip(ZipError),
    /// A zip entry could not be read.
    #[error("damaged zip archive: {0}")]
    DamagedZip(ZipError),
    /// The file does not open as a tar archive.
    #[error("not a valid tar archive: {0}")]
    NotATar(io::Error),
    /// A tar entry could not be read.
    #[error("damaged tar archive: {0}")]
    DamagedTar(io::Error),
    /// An entry's content could not be read.
    #[error("damaged archive entry `{name}`: {source}")]
    DamagedEntry { name: String, source: io::Error },
    /// The archive's declared size exceeds the free space.
    #[error("not enough free space to extract")]
    NoSpaceToExtract,
    /// A folder an entry needs is a file in the archive.
    #[error("archive entry `{entry}` collides with a file")]
    EntryCollides { entry: String },
    /// An entry name has no components.
    #[error("empty entry")]
    EmptyEntry,
    /// Two entries have the same name.
    #[error("archive entry `{entry}` appears twice")]
    EntryTwice { entry: String },
    /// Windows nodes write zip archives only.
    #[error("Windows nodes create .zip archives only")]
    ZipOnlyOnWindows,
    /// The archive to create exists.
    #[error("the archive already exists; choose another name")]
    ArchiveExists,
    /// A regular file to archive was not opened.
    #[error("missing file")]
    MissingFile,
    /// An archive was asked for with neither a destination nor a temp id.
    #[error("internal: no destination")]
    NoDestination,
    /// A temporary archive is gone or belongs to another root.
    #[error("that archive is gone")]
    ArchiveGone,
    /// A recursive permission or owner change met the entry cap.
    #[error("too many entries to change at once")]
    TooManyToChange,
    /// No account or group of that name, and it is no number.
    #[error("no {kind} `{name}` on this node")]
    NoSuchId { kind: String, name: String },
    /// A file or stream error without a path.
    #[error(transparent)]
    Io(#[from] io::Error),
    /// A JSON value did not encode or decode.
    #[error(transparent)]
    Json(#[from] serde_json::Error),
    /// A system call failed; the message is the system's.
    #[cfg(unix)]
    #[error(transparent)]
    Os(#[from] rustix::io::Errno),
    /// A condition the platform backend reports.
    #[error(transparent)]
    Backend(#[from] BackendError),
    /// A condition of an app root's file worker.
    #[cfg(target_os = "linux")]
    #[error(transparent)]
    AppWorker(#[from] AppWorkerError),
    /// A condition of the operations themselves.
    #[error(transparent)]
    Op(#[from] OpError),
    /// A zip writer error.
    #[error(transparent)]
    Zip(#[from] ZipError),
    /// An error from another part of the agent (Docker, app accounts and
    /// stores), as it was.
    #[error(transparent)]
    Agent(#[from] AgentError),
}

/// A result whose error is a [`FilesError`].
pub(crate) type FilesResult<T> = Result<T, FilesError>;

/// Each condition keeps the kind it had as an `AgentError`; the text is the
/// variant's.
impl From<FilesError> for AgentError {
    fn from(e: FilesError) -> Self {
        use FilesError as F;

        let text = e.to_string();

        match e {
            F::Agent(e) => e,
            F::Io(e) => Self::Io(e),
            F::Zip(e) => Self::Zip(e),
            F::Json(e) => Self::Json(e),
            F::Op(e) => e.into(),
            F::Backend(e) => e.into(),
            #[cfg(target_os = "linux")]
            F::AppWorker(e) => e.into(),
            #[cfg(unix)]
            F::Os(e) => Self::Os(e),
            F::Protected { .. } | F::ProtectedWithin { .. } | F::SystemFolder { .. } => Self::Denied(text),
            F::LinkOrNotFolder { .. } => Self::Invalid(text),
            F::DestinationExists | F::ExtractDestinationExists | F::EntryTwice { .. } | F::ArchiveExists => {
                Self::Exists(text)
            }
            F::ArchiveGone => Self::NotFound(text),
            F::ZipOnlyOnWindows => Self::Unsupported(text),
            F::CrossDevice
            | F::UnsafeEntry { .. }
            | F::TooManyEntries
            | F::ExpandsTooFar
            | F::ZipBomb
            | F::EntryZipBomb { .. }
            | F::UnknownArchiveType
            | F::DestinationNotAFolder { .. }
            | F::NotAZip(_)
            | F::DamagedZip(_)
            | F::NotATar(_)
            | F::DamagedTar(_)
            | F::DamagedEntry { .. }
            | F::NoSpaceToExtract
            | F::EntryCollides { .. }
            | F::EmptyEntry
            | F::MissingFile
            | F::NoDestination
            | F::TooManyToChange
            | F::NoSuchId { .. } => Self::Failed(text),
        }
    }
}

#[cfg(test)]
mod tests;
