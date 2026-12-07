//! The trash and file revisions.

use axum::Json;
use axum::extract::{Path, Query, State};
use forge_core::ServerId;
use forge_core::files::{FileOp, MAX_READ_BYTES, RootSpec};
use serde::Deserialize;
use serde_json::Value;

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};

use super::*;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RootQuery {
    pub root: Option<String>,
}

/// Trash entries of a root.
pub async fn trash(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<RootQuery>,
) -> ApiResult<Json<Value>> {
    run(&state, &caller, id, &root_id(q.root), FileOp::TrashList { root: RootSpec::Node }).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TrashBody {
    pub root: Option<String>,
    #[serde(default)]
    pub id: Option<String>,
    #[serde(default)]
    pub overwrite: bool,
}

/// Restores a trash entry to where it was.
pub async fn trash_restore(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<TrashBody>,
) -> ApiResult<Json<Value>> {
    let entry = b.id.ok_or_else(|| ApiError::bad_request("`id` is required"))?;
    let op = FileOp::TrashRestore { root: RootSpec::Node, id: entry, overwrite: b.overwrite };

    run(&state, &caller, id, &root_id(b.root), op).await
}

/// Deletes one trash entry, or all of a root's entries, for good.
pub async fn trash_purge(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Json(b): Json<TrashBody>,
) -> ApiResult<Json<Value>> {
    run(&state, &caller, id, &root_id(b.root), FileOp::TrashPurge { root: RootSpec::Node, id: b.id }).await
}

/// Saved revisions of a file.
pub async fn revisions(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<PathQuery>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::Revisions { root: RootSpec::Node, path: parse_path(q.path.as_deref())? };
    run(&state, &caller, id, &root_id(q.root), op).await
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct RevisionQuery {
    pub root: Option<String>,
    pub path: Option<String>,
    pub revision: String,
    #[serde(default)]
    pub offset: u64,
    pub length: Option<u32>,
}

/// Content of a saved revision.
pub async fn revision(
    State(state): State<FilesState>,
    caller: Caller,
    Path(id): Path<ServerId>,
    Query(q): Query<RevisionQuery>,
) -> ApiResult<Json<Value>> {
    let op = FileOp::RevisionRead {
        root: RootSpec::Node,
        path: parse_path(q.path.as_deref())?,
        revision: q.revision,
        offset: q.offset,
        length: q.length.unwrap_or(MAX_READ_BYTES),
    };
    run(&state, &caller, id, &root_id(q.root), op).await
}
