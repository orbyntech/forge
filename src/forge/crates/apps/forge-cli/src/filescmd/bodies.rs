//! Request bodies of the files endpoints the CLI calls.

use forge_api_types::file::{
    BeginUpload, BulkBody, ChownBody, CommitBody, DeleteBody, ExtractBody, FromTo, MkdirBody, OverwriteBody, SaveBody,
    TrashBody,
};
use serde_json::Value;

use crate::error::Result;

use super::*;

/// `-R` and `--dry-run` of an ownership change.
#[derive(Clone, Copy, Debug)]
pub(super) struct Recursion {
    pub recursive: bool,
    pub dry_run: bool,
}

fn owned(s: Option<&str>) -> Option<String> {
    s.map(str::to_owned)
}

/// The body of `POST …/files/uploads`: `--if-version` wins over `--overwrite`.
pub(super) fn upload_body(
    root: Option<&str>,
    path: &str,
    size: u64,
    overwrite: bool,
    if_version: Option<&str>,
) -> Result<Value> {
    let ow = match (overwrite, if_version) {
        (_, Some(v)) => OverwriteBody::Version { version: v.to_owned() },
        (true, None) => OverwriteBody::Mode("always".into()),
        (false, None) => OverwriteBody::Mode("never".into()),
    };

    let body = BeginUpload { root: owned(root), path: path.to_owned(), size, overwrite: Some(ow) };

    Ok(serde_json::to_value(body)?)
}

/// The body of `POST …/files/uploads/{id}/commit`.
pub(super) fn commit_body(sha256: String) -> Result<Value> {
    Ok(serde_json::to_value(CommitBody { sha256 })?)
}

/// The body of `POST …/files/mkdir`.
pub(super) fn mkdir_body(root: Option<&str>, path: &str, parents: bool) -> Result<Value> {
    Ok(serde_json::to_value(MkdirBody { root: owned(root), path: path.to_owned(), parents })?)
}

/// The body of `POST …/files/move` and `…/files/copy`.
pub(super) fn from_to_body(root: Option<&str>, from: &str, to: &str, overwrite: bool) -> Result<Value> {
    let body = FromTo { root: owned(root), from: from.to_owned(), to: to.to_owned(), overwrite };

    Ok(serde_json::to_value(body)?)
}

/// The body of `POST …/files/delete`.
pub(super) fn delete_body(root: Option<&str>, path: &str, permanent: bool) -> Result<Value> {
    Ok(serde_json::to_value(DeleteBody { root: owned(root), path: path.to_owned(), permanent })?)
}

/// The body of `POST …/files/save` with editor content.
pub(super) fn save_body(root: Option<&str>, path: &str, content_b64: String, version: Option<&str>) -> Result<Value> {
    let body = SaveBody { root: owned(root), path: path.to_owned(), content_b64, version: owned(version) };

    Ok(serde_json::to_value(body)?)
}

/// The body of `POST …/files/chown`.
pub(super) fn chown_body(
    root: Option<&str>,
    path: &str,
    (owner, group): (Option<String>, Option<String>),
    flags: Recursion,
) -> Result<Value> {
    let body = ChownBody {
        root: owned(root),
        path: path.to_owned(),
        owner,
        group,
        recursive: flags.recursive,
        dry_run: flags.dry_run,
    };

    Ok(serde_json::to_value(body)?)
}

/// The body of `POST …/files/extract`.
pub(super) fn extract_body(root: Option<&str>, archive: &str, dest: &str, replace: bool) -> Result<Value> {
    let body = ExtractBody { root: owned(root), archive: archive.to_owned(), dest: dest.to_owned(), replace };

    Ok(serde_json::to_value(body)?)
}

/// The body of `POST …/files/bulk`.
pub(super) fn bulk_body(
    root: Option<&str>,
    action: BulkAction,
    paths: &[String],
    to: Option<&str>,
    overwrite: bool,
) -> Result<Value> {
    let body = BulkBody { root: owned(root), action: action.api(), paths: paths.to_vec(), to: owned(to), overwrite };

    Ok(serde_json::to_value(body)?)
}

/// The body of `POST …/files/trash/restore`.
pub(super) fn restore_body(root: Option<&str>, entry: &str, overwrite: bool) -> Result<Value> {
    Ok(serde_json::to_value(TrashBody { root: owned(root), id: Some(entry.to_owned()), overwrite })?)
}
