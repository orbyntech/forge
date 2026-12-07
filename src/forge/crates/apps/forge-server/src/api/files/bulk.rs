//! Permissions, archives and bulk actions.

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use forge_core::ServerId;
use forge_core::files::{ArchiveFormat, BULK_MAX_ITEMS, FileOp, FilePath, MAX_READ_BYTES, RootSpec};
use forge_files::{Audit, FileError};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// A mode as an octal string (`"0755"`) or a number.
pub(crate) fn parse_mode(v: &Value) -> ApiResult<u32> {
    match v {
        Value::String(s) => u32::from_str_radix(s.trim_start_matches("0o"), 8)
            .map_err(|_| ApiError::bad_request("mode must be octal, such as 0644")),
        Value::Number(n) => {
            n.as_u64().and_then(|n| u32::try_from(n).ok()).ok_or_else(|| ApiError::bad_request("invalid mode"))
        }
        _ => Err(ApiError::bad_request("mode is required")),
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ChmodBody {
    pub root: Option<String>,
    pub path: String,
    pub mode: Value,
    #[serde(default)]
    pub recursive: bool,
    #[serde(default)]
    pub dry_run: bool,
}

/// Sets permission bits (Linux; `file.admin`, MFA). `dry_run` previews.
pub async fn chmod(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<ChmodBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::SetPermissions {
        root: RootSpec::Node,
        path: parse_path(Some(&b.path))?,
        mode: parse_mode(&b.mode)?,
        recursive: b.recursive,
        dry_run: b.dry_run,
    };
    run(&state, &caller, id, &root_id(b.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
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

/// Sets owner and/or group by name or numeric id (Linux; `file.admin`, MFA).
pub async fn chown(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<ChownBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::SetOwner {
        root: RootSpec::Node,
        path: parse_path(Some(&b.path))?,
        owner: b.owner.filter(|s| !s.is_empty()),
        group: b.group.filter(|s| !s.is_empty()),
        recursive: b.recursive,
        dry_run: b.dry_run,
    };
    run(&state, &caller, id, &root_id(b.root), op).await
}

/// The access control list of a path (Windows `icacls`, read-only).
pub async fn acl(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Acl { root: RootSpec::Node, path: parse_path(q.path.as_deref())? };
    run(&state, &caller, id, &root_id(q.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct CompressBody {
    pub root: Option<String>,
    pub sources: Vec<String>,
    pub dest: String,
    #[serde(default)]
    #[schemars(with = "Option<crate::api::schema_types::ArchiveFormat>")]
    pub format: Option<ArchiveFormat>,
}

pub(crate) fn paths(list: &[String]) -> ApiResult<Vec<FilePath>> {
    if list.is_empty() || list.len() > BULK_MAX_ITEMS {
        return Err(ApiError::bad_request(format!("choose between 1 and {BULK_MAX_ITEMS} items")));
    }

    list.iter().map(|p| parse_path(Some(p))).collect()
}

/// Packs files and folders into a new `.zip` or `.tar.gz` (no overwrite).
pub async fn compress(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<CompressBody>,
) -> ApiResult<Json<Value>> {
    let dest = parse_path(Some(&b.dest))?;
    let format = b
        .format
        .or_else(|| ArchiveFormat::from_name(dest.name().unwrap_or_default()))
        .ok_or_else(|| ApiError::bad_request("the archive name must end in .zip, .tar.gz or .tgz"))?;
    let op = FileOp::Compress { root: RootSpec::Node, sources: paths(&b.sources)?, dest: Some(dest), format };

    run(&state, &caller, id, &root_id(b.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ExtractBody {
    pub root: Option<String>,
    pub archive: String,
    pub dest: String,
    /// Replace an existing folder `dest`: unpack next to it, then swap it in
    /// (needs `file.delete` too). Without it an existing `dest` is a `409`.
    #[serde(default)]
    pub replace: bool,
}

/// Unpacks an archive into a new folder (or, with `replace`, swaps it in for
/// an existing one), refusing unsafe entries.
pub async fn extract(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<ExtractBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Extract {
        root: RootSpec::Node,
        archive: parse_path(Some(&b.archive))?,
        dest: parse_path(Some(&b.dest))?,
        replace: b.replace,
    };
    run(&state, &caller, id, &root_id(b.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum BulkAction {
    Copy,
    Move,
    Trash,
    Delete,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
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

/// Copies, moves or deletes many items; one result per item.
pub async fn bulk(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<BulkBody>,
) -> ApiResult<Json<Value>> {
    let items = paths(&b.paths)?;
    let root = root_id(b.root);

    let to = match (&b.action, &b.to) {
        (BulkAction::Copy | BulkAction::Move, Some(t)) => Some(parse_path(Some(t))?),
        (BulkAction::Copy | BulkAction::Move, None) => return Err(ApiError::bad_request("copy and move need `to`")),
        _ => None,
    };

    let who = actor(&caller);
    let mut results = Vec::with_capacity(items.len());
    let (mut ok, mut failed) = (0usize, 0usize);

    for p in items {
        let target = match (&to, p.name()) {
            (Some(dir), Some(name)) => Some(dir.join(name).map_err(ApiError::bad_request)?),
            _ => None,
        };

        let op = match (&b.action, target) {
            (BulkAction::Copy, Some(t)) => {
                FileOp::Copy { root: RootSpec::Node, from: p.clone(), to: t, overwrite: b.overwrite }
            }
            (BulkAction::Move, Some(t)) => {
                FileOp::Rename { root: RootSpec::Node, from: p.clone(), to: t, overwrite: b.overwrite }
            }
            (BulkAction::Trash, _) => FileOp::Delete { root: RootSpec::Node, path: p.clone(), permanent: false },
            (BulkAction::Delete, _) => FileOp::Delete { root: RootSpec::Node, path: p.clone(), permanent: true },
            _ => {
                failed += 1;
                results.push(json!({ "path": p.to_string(), "ok": false, "error": "the root itself cannot be moved" }));

                continue;
            }
        };

        match state.files.run(&who, id, &root, op, Audit::Record).await {
            Ok(_) => {
                ok += 1;
                results.push(json!({ "path": p.to_string(), "ok": true }));
            }
            Err(e) => {
                failed += 1;

                // Authorization failures stop the batch: the rest would fail too.
                let stop = matches!(e, FileError::StepUp(_));
                results.push(json!({ "path": p.to_string(), "ok": false, "error": e.to_string() }));

                if stop {
                    return Err(api_error(e));
                }
            }
        }
    }

    Ok(Json(json!({ "ok": ok, "failed": failed, "results": results })))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ArchiveBody {
    pub root: Option<String>,
    pub paths: Vec<String>,
    #[serde(default)]
    #[schemars(with = "Option<crate::api::schema_types::ArchiveFormat>")]
    pub format: Option<ArchiveFormat>,
}

/// Packs a selection into a temporary archive for download (read access).
pub async fn make_archive(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<ArchiveBody>,
) -> ApiResult<Json<Value>> {
    let format = b.format.unwrap_or(ArchiveFormat::Zip);
    let op = FileOp::Compress { root: RootSpec::Node, sources: paths(&b.paths)?, dest: None, format };

    run(&state, &caller, id, &root_id(b.root), op).await
}

/// Streams a temporary archive as an attachment, then deletes it.
pub async fn download_archive(
    State(state): State<FilesState>,
    caller: Caller,
    Path((id, archive)): Path<(ServerId, String)>,
    Query(q): Query<RootQuery>,
) -> ApiResult<Response> {
    let root = root_id(q.root);
    let who = actor(&caller);
    let read =
        |offset: u64| FileOp::TempRead { root: RootSpec::Node, id: archive.clone(), offset, length: MAX_READ_BYTES };
    let first = state.files.run(&who, id, &root, read(0), Audit::Skip).await.map_err(api_error)?;
    let size = first["size"].as_u64().unwrap_or(0);
    let head =
        decode(&first).map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, crate::error_codes::BAD_NODE_RESPONSE, e))?;
    state
        .files
        .audit(
            &who,
            id,
            forge_core::audit_actions::FILE_DOWNLOAD,
            json!({ "root": root, "archive": archive, "size": size }),
        )
        .await;
    let start = head.len() as u64;
    let (files, archive2, root2) = (state.files.clone(), archive.clone(), root.clone());
    let stream = futures::stream::unfold(
        (Some(head), start, false),
        move |(pending, offset, done): (Option<Vec<u8>>, u64, bool)| {
            let (files, who, root, archive) = (files.clone(), who.clone(), root2.clone(), archive2.clone());
            async move {
                if done {
                    return None;
                }

                if let Some(chunk) = pending {
                    return Some((Ok(Bytes::from(chunk)), (None, offset, false)));
                }

                if offset >= size {
                    // Finished: remove the temporary archive.
                    let del = FileOp::TempDelete { root: RootSpec::Node, id: archive };
                    let _ = files.run(&who, id, &root, del, Audit::Skip).await;

                    return None;
                }

                let op = FileOp::TempRead { root: RootSpec::Node, id: archive, offset, length: MAX_READ_BYTES };

                match files
                    .run(&who, id, &root, op, Audit::Skip)
                    .await
                    .map_err(|e| e.to_string())
                    .and_then(|v| decode(&v))
                {
                    Ok(c) if !c.is_empty() => {
                        let next = offset + c.len() as u64;
                        Some((Ok(Bytes::from(c)), (None, next, false)))
                    }
                    Ok(_) => None,
                    Err(e) => Some((Err(std::io::Error::other(e)), (None, size, true))),
                }
            }
        },
    );
    let ext = first["ext"].as_str().unwrap_or("zip");

    // Fused: a consumer that polls again after the end gets None, not a panic.
    let mut out = Body::from_stream(futures::StreamExt::fuse(stream)).into_response();
    let h = out.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    h.insert(header::CONTENT_DISPOSITION, disposition(&format!("files.{ext}")));
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'"));

    Ok(out)
}
