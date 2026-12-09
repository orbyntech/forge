//! The platform backend traits ([`Fs`], [`FileIo`]) with their metadata and error types.

use forge_core::files::EntryKind;

use crate::error::{AgentError, AgentResult};

/// Metadata of one entry as the backends report it (links not followed).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Meta {
    pub kind: Kind,
    pub size: u64,
    pub modified_ms: i64,
    pub mode: Option<u32>,
    pub uid: Option<u32>,
    pub gid: Option<u32>,
    pub nlink: u64,
    /// Device and inode (Linux): mount detection and hard links.
    pub dev: u64,
    pub ino: u64,
    pub readonly: bool,
    pub hidden: bool,
    pub link_target: Option<String>,
    /// Opaque identity-and-content token.
    pub version: String,
}

/// [`EntryKind`] with a default, for [`Meta`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Kind {
    File,
    Dir,
    Symlink,
    #[default]
    Other,
}

impl From<Kind> for EntryKind {
    fn from(k: Kind) -> Self {
        match k {
            Kind::File => EntryKind::File,
            Kind::Dir => EntryKind::Dir,
            Kind::Symlink => EntryKind::Symlink,
            Kind::Other => EntryKind::Other,
        }
    }
}

/// Errors callers branch on.
#[derive(Debug)]
pub(crate) enum FsError {
    /// Rename across filesystems: copy instead.
    CrossDevice,
    /// The destination exists.
    Exists,
    Other(AgentError),
}

impl From<AgentError> for FsError {
    fn from(e: AgentError) -> Self {
        Self::Other(e)
    }
}

impl FsError {
    /// The error reported when the caller does not branch on this one.
    pub(super) fn into_error(self) -> AgentError {
        match self {
            Self::CrossDevice => AgentError::failed("the source and destination are on different filesystems"),
            Self::Exists => AgentError::exists("the destination already exists"),
            Self::Other(e) => e,
        }
    }
}

/// Why an upload commit failed, and whether its partial file stays.
pub(super) enum CommitError {
    /// The client can resume or commit again: the partial file is kept.
    Resumable(AgentError),
    /// Anything else: the partial file is removed (F-08).
    Final(AgentError),
}

impl From<AgentError> for CommitError {
    fn from(e: AgentError) -> Self {
        Self::Final(e)
    }
}

/// Positional reads and writes on an open file.
pub(crate) trait FileIo {
    fn read_at(&self, buf: &mut [u8], offset: u64) -> AgentResult<usize>;
    fn write_all_at(&self, buf: &[u8], offset: u64) -> AgentResult<()>;
    fn meta(&self) -> AgentResult<Meta>;
    fn sync(&self) -> AgentResult<()>;
    /// Owner and permission bits like `like` (Linux; no-op on Windows).
    fn chown_like(&self, like: &Meta) -> AgentResult<()>;
}

/// A root opened on this node. Paths are component slices below the root's
/// base; implementations resolve them without following links.
pub(crate) trait Fs {
    type File: FileIo;
    fn stat(&self, path: &[String]) -> AgentResult<Meta>;
    /// Names in a directory (without `.`/`..`), the count of names that are
    /// not UTF-8, and whether the listing was cut at [`MAX_DIR_ENTRIES`].
    fn read_dir(&self, path: &[String]) -> AgentResult<(Vec<String>, usize, bool)>;
    /// Opens an existing file for reading.
    fn open_read(&self, path: &[String]) -> AgentResult<Self::File>;
    /// Opens a file for writing; `create` makes it (mode `0600`) if missing,
    /// `truncate` empties it. Fails on links and non-regular files.
    fn open_write(&self, path: &[String], create: bool, truncate: bool) -> AgentResult<Self::File>;
    fn mkdir(&self, path: &[String]) -> Result<(), FsError>;
    /// Renames within this root, or into `to_root` (another root of this
    /// platform, such as the trash).
    fn rename(&self, from: &[String], to_root: &Self, to: &[String], replace: bool) -> Result<(), FsError>;
    /// Swaps two entries of this root in one atomic step (Linux
    /// `RENAME_EXCHANGE`). `Ok(false)` when the platform or filesystem cannot,
    /// so the caller falls back to two renames.
    fn exchange(&self, a: &[String], b: &[String]) -> AgentResult<bool>;
    fn remove_file(&self, path: &[String]) -> AgentResult<()>;
    fn remove_dir(&self, path: &[String]) -> AgentResult<()>;
    fn symlink(&self, target: &str, path: &[String]) -> AgentResult<()>;
    /// Gives a new entry the owner and group of its parent (Linux).
    fn inherit_owner(&self, path: &[String]) -> AgentResult<()>;
    /// Free bytes on the filesystem holding `path`'s parent, if known.
    fn free_bytes(&self, path: &[String]) -> Option<u64>;
    /// Whether `(dev, ino)` is a file in a protected location (hard links).
    fn is_protected_inode(&self, dev: u64, ino: u64) -> bool;
    /// Sets permission bits (regular files and directories only).
    fn set_mode(&self, path: &[String], mode: u32) -> AgentResult<()>;
    /// Sets owner and/or group (links are changed, never followed).
    fn set_owner(&self, path: &[String], uid: Option<u32>, gid: Option<u32>) -> AgentResult<()>;
    /// The access control list as text (Windows `icacls`; Linux: mode only).
    fn acl(&self, path: &[String]) -> AgentResult<String>;
    /// Forge's private store (`trash`, `revisions`) for this node.
    fn store(&self, sub: &str) -> AgentResult<Self>
    where
        Self: Sized;
}
