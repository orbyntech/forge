//! The `forge nodes files` subcommands and their flags.

use std::path::PathBuf;

use clap::Subcommand;
use forge_api_types::file;

use super::*;

#[derive(Subcommand, Debug)]
pub enum FilesCmd {
    /// Roots you can browse on the node (whole node, services,
    /// containers); `roots add|remove` approve or drop extra roots.
    #[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
    Roots {
        #[arg(required = true)]
        node: Option<String>,
        #[command(subcommand)]
        op: Option<RootsCmd>,
    },
    /// List a directory.
    Ls {
        node: String,
        #[arg(default_value = "")]
        path: String,
        #[arg(long)]
        root: Option<String>,
        /// Include hidden entries.
        #[arg(long, short = 'a')]
        all: bool,
        /// Include hidden entries (same as --all).
        #[arg(long)]
        hidden: bool,
        /// Entries per call.
        #[arg(long, default_value_t = 1000)]
        limit: u32,
        /// Skip this many entries first (the next page starts at offset + limit).
        #[arg(long, default_value_t = 0)]
        offset: u32,
    },
    /// File or directory details (size, mode, owner, version).
    Stat {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
    },
    /// Print a file's content to stdout (text or bytes).
    Cat {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
        /// Stop after this many bytes.
        #[arg(long, default_value_t = 10 * 1024 * 1024)]
        max_bytes: u64,
    },
    /// SHA-256 of a file.
    Hash {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
    },
    /// Download a file (never overwrites a local file unless --force).
    Download {
        node: String,
        remote: String,
        local: PathBuf,
        #[arg(long)]
        root: Option<String>,
        #[arg(long)]
        force: bool,
    },
    /// Upload a file (chunked, SHA-256 verified on the node).
    Upload {
        node: String,
        local: PathBuf,
        remote: String,
        #[arg(long)]
        root: Option<String>,
        /// Replace an existing file.
        #[arg(long)]
        overwrite: bool,
        /// Replace only if the remote file still has this version (from `stat`).
        #[arg(long, conflicts_with = "overwrite")]
        if_version: Option<String>,
    },
    /// Create a directory.
    Mkdir {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
        /// Create missing parent folders too; an existing folder is not an error.
        #[arg(long, short = 'p')]
        parents: bool,
    },
    /// Move or rename within a root.
    Mv {
        node: String,
        from: String,
        to: String,
        #[arg(long)]
        root: Option<String>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Copy within a root.
    Cp {
        node: String,
        from: String,
        to: String,
        #[arg(long)]
        root: Option<String>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Delete (to the node's trash unless --permanent).
    Rm {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
        /// Delete permanently instead of moving to trash.
        #[arg(long)]
        permanent: bool,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Write stdin (or --from) to a file, with a version check.
    Save {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
        /// Local file to save (default: stdin).
        #[arg(long)]
        from: Option<PathBuf>,
        /// The version you read (from `stat`); omit to create a new file.
        #[arg(long)]
        if_version: Option<String>,
    },
    /// Search names and/or content under a path.
    Search {
        node: String,
        #[arg(default_value = "")]
        path: String,
        #[arg(long)]
        root: Option<String>,
        /// File name pattern (glob).
        #[arg(long)]
        name: Option<String>,
        /// Content pattern.
        #[arg(long)]
        content: Option<String>,
        #[arg(long)]
        regex: bool,
        #[arg(long)]
        case_sensitive: bool,
    },
    /// The node's file trash.
    #[command(subcommand)]
    Trash(TrashCmd),
    /// Saved revisions of a file.
    Revisions {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
    },
    /// Create an empty file (fails if it exists).
    Touch {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
    },
    /// Rename an entry in place (the new name stays in the same folder).
    Rename {
        node: String,
        path: String,
        new_name: String,
        #[arg(long)]
        root: Option<String>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Set permission bits (Linux; administrators, MFA). MODE is octal, e.g. 0644.
    Chmod {
        node: String,
        mode: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
        /// Also everything inside folders.
        #[arg(long, short = 'R')]
        recursive: bool,
        /// Only count what would change.
        #[arg(long)]
        dry_run: bool,
    },
    /// Set owner and/or group (Linux; administrators, MFA). SPEC is OWNER, OWNER:GROUP or :GROUP.
    Chown {
        node: String,
        spec: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
        #[arg(long, short = 'R')]
        recursive: bool,
        #[arg(long)]
        dry_run: bool,
    },
    /// Show the access control list (Windows) or mode (Linux), read-only.
    Acl {
        node: String,
        path: String,
        #[arg(long)]
        root: Option<String>,
    },
    /// Pack files and folders into a new .zip or .tar.gz on the node.
    Compress {
        node: String,
        /// The archive to create; the format follows the name.
        dest: String,
        #[arg(required = true)]
        sources: Vec<String>,
        #[arg(long)]
        root: Option<String>,
    },
    /// Unpack a .zip, .tar, .tar.gz or .tgz into a new folder on the node.
    Extract {
        node: String,
        archive: String,
        dest: String,
        #[arg(long)]
        root: Option<String>,
        /// Replace an existing destination folder atomically (unpack to a
        /// temporary folder, then swap; needs `file.delete`).
        #[arg(long)]
        replace: bool,
    },
    /// Copy, move, trash or delete many entries in one call (one result each).
    Bulk {
        node: String,
        #[arg(value_enum)]
        action: BulkAction,
        #[arg(required = true)]
        paths: Vec<String>,
        /// Destination folder for copy and move.
        #[arg(long)]
        to: Option<String>,
        #[arg(long)]
        root: Option<String>,
        #[arg(long)]
        overwrite: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Download several entries as one archive (never overwrites unless --force).
    Archive {
        node: String,
        local: PathBuf,
        #[arg(required = true)]
        paths: Vec<String>,
        #[arg(long)]
        root: Option<String>,
        /// zip (default) or tar_gz.
        #[arg(long, default_value = "zip")]
        format: String,
        #[arg(long)]
        force: bool,
    },
    /// Temporary SFTP access for a node.
    #[command(subcommand)]
    Sftp(SftpCmd),
}

#[derive(clap::ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum BulkAction {
    Copy,
    Move,
    Trash,
    Delete,
}

impl BulkAction {
    /// The action as the API names it.
    pub(super) const fn api(self) -> file::BulkAction {
        match self {
            Self::Copy => file::BulkAction::Copy,
            Self::Move => file::BulkAction::Move,
            Self::Trash => file::BulkAction::Trash,
            Self::Delete => file::BulkAction::Delete,
        }
    }

    /// The action's wire name.
    #[cfg(test)]
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Move => "move",
            Self::Trash => "trash",
            Self::Delete => "delete",
        }
    }
}
