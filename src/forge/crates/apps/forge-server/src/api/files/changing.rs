//! Creating, renaming, moving and deleting files.

use axum::Json;
use axum::extract::{Path, State};
use base64::Engine as _;
use forge_core::ServerId;
use forge_core::files::{FileOp, RootSpec};
use serde::Deserialize;
use serde_json::Value;

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct MkdirBody {
    pub root: Option<String>,
    pub path: String,
    /// Create missing parent folders too (like `mkdir -p`); an existing
    /// folder is then not an error.
    #[serde(default)]
    pub parents: bool,
}

/// Creates a directory (with `parents`, every missing folder on the way).
pub async fn mkdir(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<MkdirBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Mkdir { root: RootSpec::Node, path: parse_path(Some(&b.path))?, parents: b.parents };
    run(&state, &caller, id, &root_id(b.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct FromTo {
    pub root: Option<String>,
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub overwrite: bool,
}

/// Renames or moves a file or directory within a root.
pub async fn move_entry(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<FromTo>,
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
    Json(b): Json<FromTo>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Copy {
        root: RootSpec::Node,
        from: parse_path(Some(&b.from))?,
        to: parse_path(Some(&b.to))?,
        overwrite: b.overwrite,
    };
    run(&state, &caller, id, &root_id(b.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct DeleteBody {
    pub root: Option<String>,
    pub path: String,
    #[serde(default)]
    pub permanent: bool,
}

/// Moves an entry to the trash, or deletes it permanently.
pub async fn delete_entry(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<DeleteBody>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Delete { root: RootSpec::Node, path: parse_path(Some(&b.path))?, permanent: b.permanent };
    run(&state, &caller, id, &root_id(b.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SaveBody {
    pub root: Option<String>,
    pub path: String,
    pub content_b64: String,
    /// The version the editor opened; absent to create a new file.
    #[serde(default)]
    pub version: Option<String>,
}

/// Saves editor content atomically; `409` if the file changed since `version`.
pub async fn save(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<SaveBody>,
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
