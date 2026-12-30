//! Alarms of a workspace (#11, D-087).
//!
//! Alarm lists are authorized on the workspace (`alert.view`,
//! `alert.manage`) and filtered to resources the caller may `view`, so an
//! alarm never shows a node or service the caller cannot see. A firing alarm
//! that an active silence covers says so (`silence`, D-112): it is still
//! evaluated, only its notifications wait.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_alerts::alarms::Recovering;
use forge_alerts::silence::SilenceMark;
use forge_core::alerts::{Alarm, AlarmEvent, AlarmFilter};
use forge_core::*;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::alerts::bad_input;
use crate::api::areas::{HealthArea, HealthState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct AlarmQuery {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Only firing alarms.
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub rule: Option<AlertRuleId>,
    /// Only this server's alarms.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub server: Option<ServerId>,
    /// Only alarms fired at or after this time (epoch ms).
    #[serde(default)]
    pub since: Option<i64>,
    /// Only alarms fired before this time (epoch ms).
    #[serde(default)]
    pub until: Option<i64>,
    /// Cursor: `<fired_at ms>:<alarm id>` of the last row of the previous
    /// page, or a plain epoch ms (the same as `until`).
    #[serde(default)]
    pub before: Option<String>,
    /// 1–500, default 100.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// A parsed alarm list cursor: a keyset position and/or an upper time bound.
type AlarmCursor = (Option<(Timestamp, AlarmId)>, Option<Timestamp>);

/// Reads an alarm list cursor: `<ms>:<id>` (a keyset position) or `<ms>`
/// (a time bound, merged into `until`).
fn alarm_cursor(before: &str) -> ApiResult<AlarmCursor> {
    let bad = || ApiError::bad_request("before must be `<epoch ms>:<alarm id>` or `<epoch ms>`");

    match before.split_once(':') {
        Some((ms, id)) => {
            let ms = ms.parse::<i64>().map_err(|_| bad())?;
            let id = id.parse::<AlarmId>().map_err(|_| bad())?;

            Ok((Some((Timestamp(ms), id)), None))
        }
        None => Ok((None, Some(Timestamp(before.parse::<i64>().map_err(|_| bad())?)))),
    }
}

/// An alarm with the silence that holds its notifications back now.
#[derive(Debug, Serialize)]
pub struct AlarmView {
    #[serde(flatten)]
    pub alarm: Alarm,
    /// Present while the alarm fires and an active silence covers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub silence: Option<SilenceMark>,
    /// Present while the alarm still fires although its problem is over: the
    /// recovery time of its rule runs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recovering: Option<Recovering>,
}

/// An alarm, its silence and its timeline.
#[derive(Debug, Serialize)]
pub struct AlarmDetail {
    #[serde(flatten)]
    pub alarm: AlarmView,
    pub events: Vec<AlarmEvent>,
}

/// Adds to each alarm the silence that covers it now and its recovery time.
async fn views(state: &HealthArea, alarms: Vec<Alarm>) -> ApiResult<Vec<AlarmView>> {
    let marks = state.notifier.silences.marks(&alarms).await?;
    let recovering = state.alarms.recovering(&alarms).await?;

    Ok(alarms
        .into_iter()
        .zip(marks)
        .zip(recovering)
        .map(|((alarm, silence), recovering)| AlarmView { alarm, silence, recovering })
        .collect())
}

/// Drops alarms on resources the caller cannot `view`.
async fn visible(caller: &Caller, alarms: Vec<Alarm>) -> Vec<Alarm> {
    let refs = alarms.iter().map(Alarm::seen_through).collect();
    let ok = caller.can_many(Action::View, refs).await;

    alarms.into_iter().zip(ok).filter(|(_, ok)| *ok).map(|(a, _)| a).collect()
}

/// `GET /api/v1/alarms`: newest first.
pub async fn list_alarms(
    State(state): State<HealthState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<AlarmQuery>,
) -> ApiResult<Json<Vec<AlarmView>>> {
    let ws = q.workspace.unwrap_or(default);
    caller.authorize(Action::AlertView, EntityRef::workspace(ws)).await?;
    let limit = q.limit.unwrap_or(100).clamp(1, 500);
    let (before, until_cursor) = q.before.as_deref().map(alarm_cursor).transpose()?.unwrap_or((None, None));

    let until = match (q.until.map(Timestamp), until_cursor) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    };

    let mut filter = AlarmFilter {
        workspaces: Some(vec![ws]),
        active: q.active,
        rule: q.rule,
        resource: q.server.map(|s| EntityRef::new(EntityKind::Server, s)),
        since: q.since.map(Timestamp),
        until,
        before,
    };

    // The view filter runs after the query, so page on until the list is
    // full or the alarms run out (review of #23); bounded.
    let mut out: Vec<Alarm> = Vec::new();

    for _ in 0..20 {
        let page = state.alarms.page(&filter, limit).await?;
        let full = page.len() == limit as usize;
        filter.before = page.last().map(|a| (a.fired_at, a.id));
        out.extend(visible(&caller, page).await);

        if out.len() >= limit as usize || !full {
            break;
        }
    }

    out.truncate(limit as usize);

    Ok(Json(views(&state, out).await?))
}

/// An alarm the caller may see: `alert.view` on its workspace and `view` on
/// its resource. Hidden ones answer `404` (no existence leak).
async fn alarm_for(state: &HealthArea, caller: &Caller, id: AlarmId, action: Action) -> ApiResult<Alarm> {
    let a = state.alarms.get(id).await.map_err(|_| ApiError::not_found("alarm not found"))?;
    let ok = caller.can_many(Action::View, vec![a.seen_through()]).await;
    if !ok.first().copied().unwrap_or(false) {
        return Err(ApiError::not_found("alarm not found"));
    }

    caller.authorize(action, EntityRef::workspace(a.workspace_id)).await?;

    Ok(a)
}

/// `GET /api/v1/alarms/{id}`: the alarm and its timeline.
pub async fn get_alarm(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<AlarmId>,
) -> ApiResult<Json<AlarmDetail>> {
    let a = alarm_for(&state, &caller, id, Action::AlertView).await?;
    let events = state.alarms.events(id).await?;
    let alarm = views(&state, vec![a]).await?.pop().ok_or_else(|| ApiError::not_found("alarm not found"))?;

    Ok(Json(AlarmDetail { alarm, events }))
}

/// `POST /api/v1/alarms/{id}/acknowledge`: marks that someone is on it. It
/// does not resolve the alarm.
pub async fn acknowledge(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<AlarmId>,
    body: Option<Json<forge_api_types::alert::NoteInput>>,
) -> ApiResult<Json<Alarm>> {
    let a = alarm_for(&state, &caller, id, Action::AlertManage).await?;
    let note = forge_alerts::alarms::clean_note(&body.map(|b| b.0.note).unwrap_or_default()).map_err(bad_input)?;
    state.alarms.room_for_event(id).await?;
    let alarm = state.alarms.acknowledge(id, caller.principal(), &note).await?;
    caller
        .audit(
            forge_core::audit_actions::ALERT_ALARM_ACKNOWLEDGE,
            &a.resource,
            Some(a.workspace_id),
            json!({ "alarm": id }),
        )
        .await;

    Ok(Json(alarm))
}

/// `POST /api/v1/alarms/{id}/unacknowledge`.
pub async fn unacknowledge(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<AlarmId>,
) -> ApiResult<Json<Alarm>> {
    let a = alarm_for(&state, &caller, id, Action::AlertManage).await?;
    state.alarms.room_for_event(id).await?;
    let alarm = state.alarms.unacknowledge(id, caller.principal()).await?;
    caller
        .audit(
            forge_core::audit_actions::ALERT_ALARM_UNACKNOWLEDGE,
            &a.resource,
            Some(a.workspace_id),
            json!({ "alarm": id }),
        )
        .await;

    Ok(Json(alarm))
}

/// `POST /api/v1/alarms/{id}/notes`.
pub async fn add_note(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<AlarmId>,
    Json(input): Json<forge_api_types::alert::NoteInput>,
) -> ApiResult<StatusCode> {
    let a = alarm_for(&state, &caller, id, Action::AlertManage).await?;
    let note = forge_alerts::alarms::clean_note(&input.note).map_err(bad_input)?;
    if note.is_empty() {
        return Err(ApiError::bad_request("the note is empty"));
    }

    state.alarms.room_for_event(id).await?;
    state.alarms.add_note(id, caller.principal(), &note).await?;
    caller
        .audit(forge_core::audit_actions::ALERT_ALARM_NOTE, &a.resource, Some(a.workspace_id), json!({ "alarm": id }))
        .await;

    Ok(StatusCode::NO_CONTENT)
}
