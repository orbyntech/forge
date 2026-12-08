//! The file explorer: the bodies of `POST /servers/{id}/files/…`. `root` is
//! a root id (`app:web`); absent means the whole-node root.

use serde::{Deserialize, Serialize};

/// How an upload treats an existing file: `"never"`, `"always"` or
/// `{ "version": "…" }` (replace only that version).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(untagged)]
pub enum OverwriteBody {
    Mode(String),
    Version { version: String },
}

/// `POST …/files/uploads`: starts a resumable upload.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BeginUpload {
    pub root: Option<String>,
    pub path: String,
    pub size: u64,
    /// `"never"` (default), `"always"` or `{ "version": "…" }`.
    #[serde(default)]
    pub overwrite: Option<OverwriteBody>,
}

/// `POST …/files/uploads/{upload}/commit`: the SHA-256 of the whole file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct CommitBody {
    pub sha256: String,
}

/// `POST …/files/mkdir`: a new directory.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MkdirBody {
    pub root: Option<String>,
    pub path: String,
    /// Create missing parent folders too (like `mkdir -p`); an existing
    /// folder is then not an error.
    #[serde(default)]
    pub parents: bool,
}

/// `POST …/files/move` and `…/files/copy`: a source and a target path.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct FromTo {
    pub root: Option<String>,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub overwrite: bool,
}

/// `POST …/files/delete`: to the trash, or for good with `permanent`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct DeleteBody {
    pub root: Option<String>,
    pub path: String,
    #[serde(default)]
    pub permanent: bool,
}

/// `POST …/files/save`: editor content, base64-encoded.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SaveBody {
    pub root: Option<String>,
    pub path: String,
    pub content_b64: String,
    /// The version the editor opened; absent to create a new file.
    #[serde(default)]
    pub version: Option<String>,
}

/// `POST …/files/chown`: a new owner and/or group, by name or numeric id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ChownBody {
    pub root: Option<String>,
    pub path: String,
    #[serde(default)]
    pub owner: Option<String>,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub dry_run: bool,
}

/// `POST …/files/extract`: unpacks an archive into a folder.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExtractBody {
    pub root: Option<String>,
    pub archive: String,
    pub dest: String,
    /// Replace an existing folder `dest`: unpack next to it, then swap it in
    /// (needs `file.delete` too). Without it an existing `dest` is a `409`.
    #[serde(default)]
    pub replace: bool,
}

/// What `POST …/files/bulk` does with every path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum BulkAction {
    Copy,
    Move,
    Trash,
    Delete,
}

/// `POST …/files/bulk`: one action on many paths.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct BulkBody {
    pub root: Option<String>,
    pub action: BulkAction,
    pub paths: Vec<String>,
    /// Destination folder for copy and move.
    #[serde(default)]
    pub to: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
}

/// `POST …/files/trash/restore` and `…/files/trash/purge`: one trash entry
/// (restore needs `id`; purge without it empties the root's trash).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct TrashBody {
    pub root: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
}

#[cfg(test)]
mod tests;
