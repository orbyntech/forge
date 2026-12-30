//! Alert rules of a workspace (#11, D-087), authorized on the workspace
//! (`alert.view`, `alert.manage`). Their alarms are in [`super::alarms`].

use axum::Json;
use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use forge_alerts::coverage::Coverage;
use forge_alerts::rules::RuleDraft;
use forge_core::alerts::{AlertRule, RuleScope, Severity, seen_through};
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
pub(super) fn bad_input(e: DomainError) -> ApiError {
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
