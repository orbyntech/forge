//! Listing, reading and downloading files.

use axum::Json;
use axum::body::{Body, Bytes};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use base64::Engine as _;
use forge_core::ServerId;
use forge_core::files::{DEFAULT_LIST_LIMIT, FileOp, RootSpec};
use forge_files::Audit;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ListQuery {
    pub root: Option<String>,
    pub path: Option<String>,
    #[serde(default)]
    pub offset: u32,
    pub limit: Option<u32>,
    #[serde(default)]
    pub hidden: bool,
}

/// One page of a directory.
pub async fn list(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<ListQuery>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::List {
        root: RootSpec::Node,
        path: parse_path(q.path.as_deref())?,
        offset: q.offset,
        limit: q.limit.unwrap_or(DEFAULT_LIST_LIMIT),
        hidden: q.hidden,
    };
    run(&state, &caller, id, &root_id(q.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct PathQuery {
    pub root: Option<String>,
    pub path: Option<String>,
}

/// Metadata of one path (links are not followed).
pub async fn stat(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Stat { root: RootSpec::Node, path: parse_path(q.path.as_deref())? };
    run(&state, &caller, id, &root_id(q.root), op).await
}

/// SHA-256 of a file.
pub async fn hash(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Hash { root: RootSpec::Node, path: parse_path(q.path.as_deref())? };
    run(&state, &caller, id, &root_id(q.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct ReadQuery {
    pub root: Option<String>,
    pub path: Option<String>,
    #[serde(default)]
    pub offset: u64,
    pub length: Option<u32>,
    pub version: Option<String>,
}

/// One range of a file for the viewer (base64 content, version token).
pub async fn read(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<ReadQuery>,
) -> ApiResult<Json<Value>> {
    // Up to 1 MiB per request (default); the node is read in 256 KiB pieces
    // in one round trip, so older agents work unchanged (#15).
    let length = q.length.unwrap_or(DOWNLOAD_CHUNK);
    state
        .files
        .read_range(
            &actor(&caller),
            id,
            &root_id(q.root),
            parse_path(q.path.as_deref())?,
            q.offset,
            length,
            q.version,
            Audit::Record,
        )
        .await
        .map(Json)
        .map_err(api_error)
}

/// `attachment; filename="…"` with a safe ASCII fallback and the UTF-8 name.
pub(crate) fn disposition(name: &str) -> HeaderValue {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let ascii: String =
        name.chars().map(|c| if c.is_ascii_graphic() && c != '"' && c != '\\' { c } else { '_' }).take(150).collect();
    let utf8: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_') {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();

    HeaderValue::from_str(&format!("attachment; filename=\"{ascii}\"; filename*=UTF-8''{utf8}"))
        .unwrap_or_else(|_| HeaderValue::from_static("attachment"))
}

pub(crate) fn decode(v: &Value) -> Result<Vec<u8>, String> {
    base64::engine::general_purpose::STANDARD
        .decode(v["content_b64"].as_str().unwrap_or_default())
        .map_err(|_| "the node sent invalid content".to_owned())
}

/// Streams a whole file. Every chunk is pinned to the version read first:
/// if the file changes mid-download the stream fails instead of mixing
/// versions. One `file.download` audit event covers the transfer.
pub async fn download(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Response> {
    let root = root_id(q.root);
    let path = parse_path(q.path.as_deref())?;
    let name = path.name().ok_or_else(|| ApiError::bad_request("cannot download a directory"))?.to_owned();
    let who = actor(&caller);
    let first = state
        .files
        .read_range(&who, id, &root, path.clone(), 0, DOWNLOAD_CHUNK, None, Audit::Skip)
        .await
        .map_err(api_error)?;
    let size = first["size"].as_u64().unwrap_or(0);
    if size > MAX_DOWNLOAD {
        return Err(ApiError::new(
            StatusCode::PAYLOAD_TOO_LARGE,
            crate::error_codes::TOO_LARGE,
            "files over 512 MiB cannot be downloaded through the console; use SFTP access",
        ));
    }

    let version = first["version"].as_str().unwrap_or_default().to_owned();
    let head =
        decode(&first).map_err(|e| ApiError::new(StatusCode::BAD_GATEWAY, crate::error_codes::BAD_NODE_RESPONSE, e))?;
    state
        .files
        .audit(
            &who,
            id,
            forge_core::audit_actions::FILE_DOWNLOAD,
            json!({ "root": root, "path": path.to_string(), "size": size }),
        )
        .await;

    let start = head.len() as u64;
    let files = state.files.clone();
    let chunk_path = path.clone();
    let stream = futures::stream::unfold((Some(head), start), move |(pending, offset): (Option<Vec<u8>>, u64)| {
        let (files, who, root, version, path) =
            (files.clone(), who.clone(), root.clone(), version.clone(), chunk_path.clone());
        async move {
            if let Some(chunk) = pending {
                return Some((Ok(Bytes::from(chunk)), (None, offset)));
            }

            if offset >= size {
                return None;
            }

            let chunk =
                match files.read_range(&who, id, &root, path, offset, DOWNLOAD_CHUNK, Some(version), Audit::Skip).await
                {
                    Ok(v) => decode(&v),
                    Err(e) => Err(format!("download stopped: {e}")),
                };

            match chunk {
                Ok(c) if !c.is_empty() => {
                    let next = offset + c.len() as u64;
                    Some((Ok(Bytes::from(c)), (None, next)))
                }
                Ok(_) => None,
                Err(e) => Some((Err(std::io::Error::other(e)), (None, size))),
            }
        }
    });

    // Fused: a consumer that polls again after the end gets None, not a panic.
    let mut out = Body::from_stream(futures::StreamExt::fuse(stream)).into_response();
    let h = out.headers_mut();
    h.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/octet-stream"));
    h.insert(header::CONTENT_LENGTH, HeaderValue::from(size));
    h.insert(header::CONTENT_DISPOSITION, disposition(&name));

    // File bytes come from the node, not from Forge: never let the browser
    // render them on the console's origin.
    h.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    h.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static("sandbox; default-src 'none'"));

    Ok(out)
}
