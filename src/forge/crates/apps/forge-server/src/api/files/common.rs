//! Shared helpers of the file explorer API.

use axum::Json;
use axum::Router;
use axum::http::StatusCode;
use axum::routing::{delete, get, post};
use forge_core::ServerId;
use forge_core::files::{FileOp, FilePath, NODE_ROOT};
use forge_files::{Actor, Audit, FileError};
use serde_json::Value;

use crate::api::areas::FilesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::state::AppState;

use super::*;

/// Bytes fetched per download chunk.
/// One piece of a download: several node reads in one round trip (#15).
pub(crate) const DOWNLOAD_CHUNK: u32 = 2 * 1024 * 1024;
/// Largest file the browser download relays.
pub(crate) const MAX_DOWNLOAD: u64 = 512 * 1024 * 1024;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/servers/{id}/files/roots", get(roots).post(add_root))
        .route("/servers/{id}/files/roots/{root}", delete(delete_root))
        .route("/servers/{id}/files/list", get(list))
        .route("/servers/{id}/files/stat", get(stat))
        .route("/servers/{id}/files/read", get(read))
        .route("/servers/{id}/files/hash", get(hash))
        .route("/servers/{id}/files/download", get(download))
        .route("/servers/{id}/files/mkdir", post(mkdir))
        .route("/servers/{id}/files/move", post(move_entry))
        .route("/servers/{id}/files/copy", post(copy))
        .route("/servers/{id}/files/delete", post(delete_entry))
        .route("/servers/{id}/files/save", post(save))
        .route("/servers/{id}/files/uploads", post(begin_upload))
        .route("/servers/{id}/files/uploads/{upload}", get(upload_status).put(upload_chunk).delete(abort_upload))
        .route("/servers/{id}/files/uploads/{upload}/commit", post(commit_upload))
        .route("/servers/{id}/files/trash", get(trash))
        .route("/servers/{id}/files/trash/restore", post(trash_restore))
        .route("/servers/{id}/files/trash/purge", post(trash_purge))
        .route("/servers/{id}/files/revisions", get(revisions))
        .route("/servers/{id}/files/revision", get(revision))
        .route("/servers/{id}/files/search", post(search))
        .route("/servers/{id}/files/chmod", post(chmod))
        .route("/servers/{id}/files/chown", post(chown))
        .route("/servers/{id}/files/acl", get(acl))
        .route("/servers/{id}/files/compress", post(compress))
        .route("/servers/{id}/files/extract", post(extract))
        .route("/servers/{id}/files/bulk", post(bulk))
        .route("/servers/{id}/files/archive", post(make_archive))
        .route("/servers/{id}/files/archive/{archive}", get(download_archive))
        .route("/servers/{id}/files/sftp", get(sftp_info))
        .route("/servers/{id}/files/grants", get(list_grants).post(create_grant))
        .route("/servers/{id}/files/grants/{grant}", get(get_grant).patch(update_grant))
        .route("/servers/{id}/files/grants/{grant}/revoke", post(revoke_grant))
        .route("/servers/{id}/files/grants/{grant}/reset-password", post(reset_grant_password))
        .route("/files/grants", get(list_all_grants))
}

pub(crate) fn actor(caller: &Caller) -> Actor {
    Actor::user(caller.principal(), caller.ctx())
}

/// Maps a service refusal to an HTTP problem.
pub(crate) fn api_error(e: FileError) -> ApiError {
    let msg = e.to_string();

    match e {
        FileError::Invalid(_) => ApiError::new(StatusCode::BAD_REQUEST, crate::error_codes::BAD_REQUEST, msg),
        FileError::Denied(_) => ApiError::forbidden(msg),
        FileError::StepUp(_) => ApiError::step_up_required(msg),
        FileError::NotFound(_) => ApiError::not_found(msg),
        FileError::Conflict(_) => ApiError::conflict(msg),
        FileError::TooLarge(_) => ApiError::new(StatusCode::PAYLOAD_TOO_LARGE, crate::error_codes::TOO_LARGE, msg),
        FileError::Busy(_) => ApiError::new(StatusCode::TOO_MANY_REQUESTS, crate::error_codes::BUSY, msg),
        FileError::Unavailable(_) => ApiError::new(StatusCode::GATEWAY_TIMEOUT, crate::error_codes::NODE_TIMEOUT, msg),
        FileError::Outdated => ApiError::new(StatusCode::NOT_IMPLEMENTED, crate::error_codes::AGENT_OUTDATED, msg),
        FileError::Node(_) => ApiError::new(StatusCode::UNPROCESSABLE_ENTITY, crate::error_codes::FILE_ERROR, msg),
        FileError::Internal(_) => {
            ApiError::new(StatusCode::INTERNAL_SERVER_ERROR, crate::error_codes::INTERNAL, "internal error")
        }
    }
}

pub(crate) fn parse_path(path: Option<&str>) -> ApiResult<FilePath> {
    FilePath::parse(path.unwrap_or("/")).map_err(ApiError::bad_request)
}

pub(crate) fn root_id(root: Option<String>) -> String {
    root.unwrap_or_else(|| NODE_ROOT.to_owned())
}

/// Runs one operation (root placeholder replaced by the service).
pub(crate) async fn run(
    state: &FilesState,
    caller: &Caller,
    id: ServerId,
    root: &str,
    op: FileOp,
) -> ApiResult<Json<Value>> {
    state.files.run(&actor(caller), id, root, op, Audit::Record).await.map(Json).map_err(api_error)
}
