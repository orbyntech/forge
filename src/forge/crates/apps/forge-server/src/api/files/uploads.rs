//! Uploading files.

use axum::Json;
use axum::body::Bytes;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_api_types::file::OverwriteBody;
use forge_core::ServerId;
use forge_core::files::Overwrite;
use serde::Deserialize;
use serde_json::{Value, json};

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// Starts a resumable upload.
pub async fn begin_upload(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<forge_api_types::file::BeginUpload>,
) -> ApiResult<(StatusCode, Json<Value>)> {
    let overwrite = match b.overwrite {
        None => Overwrite::Never,
        Some(OverwriteBody::Mode(m)) if m == "never" => Overwrite::Never,
        Some(OverwriteBody::Mode(m)) if m == "always" => Overwrite::Always,
        Some(OverwriteBody::Version { version }) => Overwrite::IfVersion { version },
        Some(OverwriteBody::Mode(m)) => return Err(ApiError::bad_request(format!("unknown overwrite mode `{m}`"))),
    };

    let up = state
        .files
        .begin_upload(&actor(&caller), id, &root_id(b.root), parse_path(Some(&b.path))?, b.size, overwrite)
        .await
        .map_err(api_error)?;

    Ok((
        StatusCode::CREATED,
        Json(json!({
            "id": up.id,
            "path": up.path.to_string(),
            "size": up.size,
            "chunk_size": forge_core::files::API_TRANSFER_BYTES,
            // Chunks a client may send at once; the server keeps them in order.
            "parallel": forge_files::UPLOAD_PARALLEL,
            "expires_at": up.expires_at.0,
        })),
    ))
}

/// Bytes an upload has received, for resuming.
pub async fn upload_status(
    State(state): State<FilesState>,
    caller: Caller,
    Path((_, upload)): Path<(ServerId, String)>,
) -> ApiResult<Json<Value>> {
    let (up, received) = state.files.upload_status(&actor(&caller), &upload).await.map_err(api_error)?;
    Ok(Json(json!({
        "id": up.id,
        "path": up.path.to_string(),
        "size": up.size,
        "received": received,
        "expires_at": up.expires_at.0,
    })))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct OffsetQuery {
    pub offset: u64,
}

/// One chunk as the raw request body (at most `chunk_size` bytes).
pub async fn upload_chunk(
    State(state): State<FilesState>,
    caller: Caller,
    Path((_, upload)): Path<(ServerId, String)>,
    Query(q): Query<OffsetQuery>,
    body: Bytes,
) -> ApiResult<Json<Value>> {
    let received = state.files.upload_chunk(&actor(&caller), &upload, q.offset, &body).await.map_err(api_error)?;
    Ok(Json(json!({ "received": received })))
}

/// Verifies an upload (size, SHA-256) and moves it into place.
pub async fn commit_upload(
    State(state): State<FilesState>,
    caller: Caller,
    Path((_, upload)): Path<(ServerId, String)>,
    Json(b): Json<forge_api_types::file::CommitBody>,
) -> ApiResult<Json<Value>> {
    state.files.commit_upload(&actor(&caller), &upload, &b.sha256).await.map(Json).map_err(api_error)
}

/// Cancels an upload and removes its partial file.
pub async fn abort_upload(
    State(state): State<FilesState>,
    caller: Caller,
    Path((_, upload)): Path<(ServerId, String)>,
) -> ApiResult<StatusCode> {
    state.files.abort_upload(&actor(&caller), &upload).await.map_err(api_error)?;
    Ok(StatusCode::NO_CONTENT)
}
