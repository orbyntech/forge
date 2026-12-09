//! Creating, renaming, moving and deleting files.

use axum::Json;
use axum::extract::{Path, State};
use base64::Engine as _;
use forge_core::ServerId;
use forge_core::files::{FileOp, RootSpec};
use serde_json::Value;

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

/// Creates a directory (with `parents`, every missing folder on the way).
pub async fn mkdir(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<forge_api_types::file::MkdirBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Mkdir { root: RootSpec::Node, path: parse_path(Some(&b.path))?, parents: b.parents };
    run(&state, &caller, id, &root_id(b.root), op).await
}

/// Renames or moves a file or directory within a root.
pub async fn move_entry(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<forge_api_types::file::FromTo>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Rename {
        root: RootSpec::Node,
        from: parse_path(Some(&b.from))?,
        to: parse_path(Some(&b.to))?,
        overwrite: b.overwrite,
    };
    run(&state, &caller, id, &root_id(b.root), op).await
}

/// Copies a file or directory tree within a root.
pub async fn copy(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<forge_api_types::file::FromTo>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Copy {
        root: RootSpec::Node,
        from: parse_path(Some(&b.from))?,
        to: parse_path(Some(&b.to))?,
        overwrite: b.overwrite,
    };
    run(&state, &caller, id, &root_id(b.root), op).await
}

/// Moves an entry to the trash, or deletes it permanently.
pub async fn delete_entry(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<forge_api_types::file::DeleteBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Delete { root: RootSpec::Node, path: parse_path(Some(&b.path))?, permanent: b.permanent };
    run(&state, &caller, id, &root_id(b.root), op).await
}

/// Saves editor content atomically; `409` if the file changed since `version`.
pub async fn save(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<forge_api_types::file::SaveBody>,
) -> ApiResult<Json<Value>> {
    let content = base64::engine::general_purpose::STANDARD
        .decode(&b.content_b64)
        .map_err(|_| ApiError::bad_request("content_b64 is not valid base64"))?;
    let path = parse_path(Some(&b.path))?;

    state
        .files
        .save(&actor(&caller), id, &root_id(b.root), path, &content, b.version)
        .await
        .map(Json)
        .map_err(api_error)
}
