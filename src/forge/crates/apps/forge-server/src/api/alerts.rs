//! Alerts (#11, D-087): rules and alarms of a workspace.
//!
//! Rules and alarm lists are authorized on the workspace (`alert.view`,
//! `alert.manage`); alarm lists are also filtered to resources the caller
//! may `view`, so an alarm never shows a node or service the caller
//! cannot see. A firing alarm that an active silence covers says so
//! (`silence`, D-112): it is still evaluated, only its notifications wait.

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_alerts::coverage::Coverage;
use forge_alerts::rules::RuleDraft;
use forge_alerts::silence::SilenceMark;
use forge_core::alerts::{Alarm, AlarmEvent, AlarmFilter, AlertRule, RuleScope, Severity};
use forge_core::*;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::api::views::RuleView;

use crate::api::areas::{HealthArea, HealthState};
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

fn rule_ref(id: AlertRuleId) -> EntityRef {
    // Rules have no entity of their own; audit records name them by id.
    EntityRef::new(EntityKind::Workspace, format!("alert-rule:{id}"))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct WsQuery {
    /// The workspace (default: this deployment's workspace).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
}

/// `GET /api/v1/alert-rules`: the workspace's rules.
pub async fn list_rules(
    State(state): State<HealthState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<WsQuery>,
) -> ApiResult<Json<Vec<AlertRule>>> {
    let ws = q.workspace.unwrap_or(default);
    caller.authorize(Action::AlertView, EntityRef::workspace(ws)).await?;

    Ok(Json(state.rules.list(ws).await?))
}

/// `GET /api/v1/alert-rules/{id}`.
pub async fn get_rule(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<AlertRuleId>,
) -> ApiResult<Json<RuleView>> {
    let rule = state.rules.get(id).await.map_err(|_| ApiError::not_found("alert rule not found"))?;
    caller.authorize(Action::AlertView, EntityRef::workspace(rule.workspace_id)).await?;
    let condition = forge_alerts::describe_spec(&rule.subject, &rule.spec).ok();
    let coverage = state.coverage.of(&rule).await?;
    let coverage = shown(&caller, rule.workspace_id, coverage).await;

    Ok(Json(RuleView { rule, condition, coverage }))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RuleInput {
    /// Default: this deployment's workspace. Fixed after creation.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace_id: Option<WorkspaceId>,
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[schemars(with = "String")]
    pub severity: Severity,
    #[schemars(with = "Value")]
    pub scope: RuleScope,
    /// Observation subject, e.g. `node.agent.status`.
    pub subject: String,
    /// The condition: `{trigger, mode, recovery}` (see the REST reference).
    pub spec: Value,
}

const fn yes() -> bool {
    true
}

/// A validation failure as `400 bad_request` with its own message; other
/// errors keep their mapping.
fn bad_input(e: DomainError) -> ApiError {
    match e {
        DomainError::Invalid(m) => ApiError::bad_request(m),
        e => e.into(),
    }
}

impl From<RuleInput> for RuleDraft {
    fn from(r: RuleInput) -> Self {
        Self {
            name: r.name,
            description: r.description,
            enabled: r.enabled,
            severity: r.severity,
            scope: r.scope,
            subject: r.subject,
            spec: r.spec,
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct SubjectsQuery {
    /// The workspace whose observed health checks are listed (default: this
    /// deployment's workspace).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
}

/// What a rule can watch.
#[derive(Debug, Serialize)]
pub struct SubjectList {
    /// Every subject Forge produces, with the `health.<purpose>.{check}`
    /// patterns.
    pub subjects: Vec<forge_alerts::catalog::SubjectInfo>,
    /// Concrete `health.*` subjects observed on the workspace's
    /// services (sorted, at most 200).
    pub seen_health: Vec<String>,
}

/// `GET /api/v1/alert-subjects`: the subjects alert rules can watch.
pub async fn list_subjects(
    State(state): State<HealthState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<SubjectsQuery>,
) -> ApiResult<Json<SubjectList>> {
    let ws = q.workspace.unwrap_or(default);
    caller.authorize(Action::AlertView, EntityRef::workspace(ws)).await?;
    let seen_health = state.rules.seen_health(ws).await?;

    Ok(Json(SubjectList { subjects: forge_alerts::catalog::subjects(), seen_health }))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct TemplatesQuery {
    /// Only templates for `node`, `service`, `database` or `certificate`
    /// (`any` or none: all).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub place: Option<forge_alerts::catalog::Place>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
}

/// `GET /api/v1/alert-rule-templates`: ready-made rules (D-118).
pub async fn list_templates(
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<TemplatesQuery>,
) -> ApiResult<Json<Vec<forge_alerts::catalog::AlertTemplate>>> {
    let ws = q.workspace.unwrap_or(default);
    caller.authorize(Action::AlertView, EntityRef::workspace(ws)).await?;

    Ok(Json(forge_alerts::catalog::templates(q.place)))
}

/// A rule as it was saved, with how much of its scope it sees.
#[derive(Debug, Serialize)]
pub struct SavedRule {
    #[serde(flatten)]
    pub rule: AlertRule,
    pub coverage: Option<Coverage>,
}

/// The rule is saved already, so a coverage that cannot be counted is left
/// out rather than reported as a failure.
async fn saved(state: &HealthArea, caller: &Caller, rule: AlertRule) -> SavedRule {
    let coverage = state.coverage.of(&rule).await.unwrap_or_else(|e| {
        tracing::warn!(rule = %rule.id, error = %e, "counting what a rule sees failed");
        None
    });
    let coverage = shown(caller, rule.workspace_id, coverage).await;

    SavedRule { rule, coverage }
}

/// Without the names of resources the caller may not `view`; the counts stay.
async fn shown(caller: &Caller, ws: WorkspaceId, coverage: Option<Coverage>) -> Option<Coverage> {
    let mut coverage = coverage?;
    let refs = coverage.missing.iter().map(|m| seen_through(&m.resource, m.server_id, ws)).collect();
    let mut allowed = caller.can_many(Action::View, refs).await.into_iter();
    coverage.missing.retain(|_| allowed.next().unwrap_or(false));

    Some(coverage)
}

/// `POST /api/v1/alert-rules`.
pub async fn create_rule(
    State(state): State<HealthState>,
    caller: Caller,
    Ws(default): Ws,
    Json(input): Json<RuleInput>,
) -> ApiResult<(StatusCode, Json<SavedRule>)> {
    let ws = input.workspace_id.unwrap_or(default);
    caller.authorize(Action::AlertManage, EntityRef::workspace(ws)).await?;
    let draft = RuleDraft::from(input);
    state.rules.check_new(ws, &draft).await.map_err(bad_input)?;
    let rule = state.rules.create(ws, draft, caller.principal()).await?;
    caller
        .audit(
            forge_core::audit_actions::ALERT_RULE_CREATE,
            &rule_ref(rule.id),
            Some(ws),
            json!({ "name": rule.name, "subject": rule.subject }),
        )
        .await;

    Ok((StatusCode::CREATED, Json(saved(&state, &caller, rule).await)))
}

/// `PUT /api/v1/alert-rules/{id}`: a new revision. A changed condition,
/// scope or subject ends the rule's firing alarms on the next pass (their
/// history is not mixed with the new condition's).
pub async fn update_rule(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<AlertRuleId>,
    Json(input): Json<RuleInput>,
) -> ApiResult<Json<SavedRule>> {
    let old = state.rules.get(id).await.map_err(|_| ApiError::not_found("alert rule not found"))?;
    caller.authorize(Action::AlertManage, EntityRef::workspace(old.workspace_id)).await?;

    if input.workspace_id.is_some_and(|w| w != old.workspace_id) {
        return Err(ApiError::bad_request("a rule cannot move to another workspace"));
    }

    let draft = RuleDraft::from(input);
    state.rules.check(old.workspace_id, &draft).await.map_err(bad_input)?;
    let (rule, evaluated_changed) = state.rules.update(old, draft).await?;
    caller
        .audit(
            forge_core::audit_actions::ALERT_RULE_UPDATE,
            &rule_ref(id),
            Some(rule.workspace_id),
            json!({ "name": rule.name, "revision": rule.revision, "resets_evaluation": evaluated_changed }),
        )
        .await;

    Ok(Json(saved(&state, &caller, rule).await))
}

/// `DELETE /api/v1/alert-rules/{id}`. Its alarms stay as history; firing
/// ones end on the next pass ("the rule was deleted").
pub async fn delete_rule(
    State(state): State<HealthState>,
    caller: Caller,
    Path(id): Path<AlertRuleId>,
) -> ApiResult<StatusCode> {
    let rule = state.rules.get(id).await.map_err(|_| ApiError::not_found("alert rule not found"))?;
    caller.authorize(Action::AlertManage, EntityRef::workspace(rule.workspace_id)).await?;
    state.rules.delete(id).await?;
    caller
        .audit(
            forge_core::audit_actions::ALERT_RULE_DELETE,
            &rule_ref(id),
            Some(rule.workspace_id),
            json!({ "name": rule.name }),
        )
        .await;

    Ok(StatusCode::NO_CONTENT)
}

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
}

/// An alarm, its silence and its timeline.
#[derive(Debug, Serialize)]
pub struct AlarmDetail {
    #[serde(flatten)]
    pub alarm: AlarmView,
    pub events: Vec<AlarmEvent>,
}

/// Adds to each alarm the silence that covers it now.
async fn with_silences(state: &HealthArea, alarms: Vec<Alarm>) -> ApiResult<Vec<AlarmView>> {
    let marks = state.notifier.silences.marks(&alarms).await?;
    Ok(alarms.into_iter().zip(marks).map(|(alarm, silence)| AlarmView { alarm, silence }).collect())
}

/// What `view` is checked on for an alarm's resource. Installations and
/// ingress certificates are no Cedar entities (D-118): an installation's
/// alarm is visible to whoever may view its node, a certificate's to whoever
/// may view its workspace (as the certificate list is).
fn view_target(a: &Alarm) -> EntityRef {
    seen_through(&a.resource, a.server, a.workspace_id)
}

/// See [`view_target`].
fn seen_through(resource: &EntityRef, server: Option<ServerId>, ws: WorkspaceId) -> EntityRef {
    match resource.kind {
        EntityKind::Installation => {
            server.map_or_else(|| EntityRef::workspace(ws), |s| EntityRef::new(EntityKind::Server, s))
        }
        EntityKind::Certificate => EntityRef::workspace(ws),
        _ => resource.clone(),
    }
}

/// Drops alarms on resources the caller cannot `view`.
async fn visible(caller: &Caller, alarms: Vec<Alarm>) -> Vec<Alarm> {
    let refs = alarms.iter().map(view_target).collect();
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

    Ok(Json(with_silences(&state, out).await?))
}

/// An alarm the caller may see: `alert.view` on its workspace and `view` on
/// its resource. Hidden ones answer `404` (no existence leak).
async fn alarm_for(state: &HealthArea, caller: &Caller, id: AlarmId, action: Action) -> ApiResult<Alarm> {
    let a = state.alarms.get(id).await.map_err(|_| ApiError::not_found("alarm not found"))?;
    let ok = caller.can_many(Action::View, vec![view_target(&a)]).await;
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
    let alarm = with_silences(&state, vec![a]).await?.pop().ok_or_else(|| ApiError::not_found("alarm not found"))?;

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
