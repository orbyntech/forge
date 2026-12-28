//! Recordings of terminals (D-337).
//!
//! * `GET /api/v1/command-log/sessions/{id}/recording`: watch or download one.
//! * `GET` and `PUT /api/v1/remote-access/recordings`: what is recorded.

use axum::Json;
use axum::extract::{Path, State};
use axum::http::header;
use axum::response::{IntoResponse, Response};
use forge_api_types::remote_rules::RecordingPolicy;
use forge_core::terminal_recordings::{RecordingCut, RecordingPolicy as Policy};
use forge_core::{Action, EntityRef, audit_actions};
use serde::Serialize;

use crate::api::areas::RemoteState;
use crate::api::audit_value::audit_value;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Serialize)]
struct Watched<'a> {
    session: &'a str,
    bytes: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    cut: Option<RecordingCut>,
}

/// `GET /command-log/sessions/{id}/recording` (`remote.replay` on the
/// workspace, MFA): an asciicast v2 file. Nothing is sent before the audit
/// log has it.
pub async fn recording(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<String>,
) -> ApiResult<Response> {
    let known = state.command_log.recordings.of(std::slice::from_ref(&id)).await?.pop();
    let known = known.ok_or_else(|| ApiError::not_found("this session has no recording"))?;
    let ws = known.workspace_id;
    caller.authorize(Action::RemoteReplay, EntityRef::workspace(ws)).await?;

    let node = EntityRef::server(known.server_id);
    let read = state.command_log.recordings.read(&id).await;

    // A file that somebody changed is what an auditor wants to know about.
    if let Err(e) = &read {
        let details = audit_value(&Watched { session: &id, bytes: known.bytes, cut: known.cut });
        caller.audit_failed(audit_actions::TERMINAL_REPLAY, &node, Some(ws), details, &e.to_string()).await;
    }

    let (known, cast) = read?;
    let details = audit_value(&Watched { session: &id, bytes: known.bytes, cut: known.cut });
    caller.audit_first(audit_actions::TERMINAL_REPLAY, &node, Some(ws), details).await?;

    let headers = [
        (header::CONTENT_TYPE, "application/x-asciicast".to_owned()),
        (header::CACHE_CONTROL, "no-store".to_owned()),
        (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{}.cast\"", known.session)),
    ];

    Ok((headers, cast).into_response())
}

const fn view(p: Policy) -> RecordingPolicy {
    RecordingPolicy { record: p.record, keep_days: p.keep_days, required: p.required }
}

#[derive(Debug, Serialize)]
struct Changed {
    from: RecordingPolicy,
    to: RecordingPolicy,
}

/// `GET /remote-access/recordings`: which shells are recorded.
pub async fn get_recording_policy(
    State(state): State<RemoteState>,
    _caller: Caller,
) -> ApiResult<Json<RecordingPolicy>> {
    Ok(Json(view(state.command_log.recordings.policy().await?)))
}

/// `PUT /remote-access/recordings` (`remote.rules` on the workspace, MFA).
pub async fn set_recording_policy(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::remote_rules::RecordingPolicy>,
) -> ApiResult<Json<RecordingPolicy>> {
    let scope = EntityRef::workspace(ws);
    caller.authorize(Action::RemoteRules, scope.clone()).await?;
    let from = view(state.command_log.recordings.policy().await?);
    let new = Policy { record: req.record, keep_days: req.keep_days, required: req.required };
    state.command_log.recordings.set_policy(new).await?;
    let details = audit_value(&Changed { from, to: req });
    caller.audit(audit_actions::REMOTE_RECORDINGS_UPDATE, &scope, Some(ws), details).await;

    Ok(Json(req))
}
