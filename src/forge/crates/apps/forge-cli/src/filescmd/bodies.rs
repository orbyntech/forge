//! Request bodies of the files endpoints the CLI calls.

use serde_json::{Value, json};

use crate::error::Result;

use super::*;

/// `-R` and `--dry-run` of an ownership change.
#[derive(Clone, Copy, Debug)]
pub(super) struct Recursion {
    pub recursive: bool,
    pub dry_run: bool,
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
        (_, Some(v)) => json!({ "version": v }),
        (true, None) => json!("always"),
        (false, None) => json!("never"),
    };

    Ok(json!({ "root": root, "path": path, "size": size, "overwrite": ow }))
}

/// The body of `POST …/files/uploads/{id}/commit`.
pub(super) fn commit_body(sha256: String) -> Result<Value> {
    Ok(json!({ "sha256": sha256 }))
}

/// The body of `POST …/files/mkdir`.
pub(super) fn mkdir_body(root: Option<&str>, path: &str, parents: bool) -> Result<Value> {
    Ok(json!({ "root": root, "path": path, "parents": parents }))
}

/// The body of `POST …/files/move` and `…/files/copy`.
pub(super) fn from_to_body(root: Option<&str>, from: &str, to: &str, overwrite: bool) -> Result<Value> {
    Ok(json!({ "root": root, "from": from, "to": to, "overwrite": overwrite }))
}

/// The body of `POST …/files/delete`.
pub(super) fn delete_body(root: Option<&str>, path: &str, permanent: bool) -> Result<Value> {
    Ok(json!({ "root": root, "path": path, "permanent": permanent }))
}

/// The body of `POST …/files/save` with editor content.
pub(super) fn save_body(root: Option<&str>, path: &str, content_b64: String, version: Option<&str>) -> Result<Value> {
    Ok(json!({ "root": root, "path": path, "content_b64": content_b64, "version": version }))
}

/// The body of `POST …/files/chown`.
pub(super) fn chown_body(
    root: Option<&str>,
    path: &str,
    (owner, group): (Option<String>, Option<String>),
    flags: Recursion,
) -> Result<Value> {
    Ok(json!({
        "root": root, "path": path, "owner": owner, "group": group,
        "recursive": flags.recursive, "dry_run": flags.dry_run,
    }))
}

/// The body of `POST …/files/extract`.
pub(super) fn extract_body(root: Option<&str>, archive: &str, dest: &str, replace: bool) -> Result<Value> {
    Ok(json!({ "root": root, "archive": archive, "dest": dest, "replace": replace }))
}

/// The body of `POST …/files/bulk`.
pub(super) fn bulk_body(
    root: Option<&str>,
    action: BulkAction,
    paths: &[String],
    to: Option<&str>,
    overwrite: bool,
) -> Result<Value> {
    Ok(json!({ "root": root, "action": action.as_str(), "paths": paths, "to": to, "overwrite": overwrite }))
}

/// The body of `POST …/files/trash/restore`.
pub(super) fn restore_body(root: Option<&str>, entry: &str, overwrite: bool) -> Result<Value> {
    Ok(json!({ "root": root, "id": entry, "overwrite": overwrite }))
}
