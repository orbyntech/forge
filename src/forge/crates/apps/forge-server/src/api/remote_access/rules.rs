//! Rules for commands and shells on nodes (D-336).

use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use forge_api_types::remote_rules::{ApprovalTimes, MatchedRule, Named, NewRule, Rule, Tested};
use forge_core::login_grants::Grantee;
use forge_core::remote_requests::ApprovalTimes as Times;
use forge_core::remote_rules::{RemoteRule, RuleAccounts, RuleResult};
use forge_core::{Action, EntityRef, RemoteRuleId, WorkspaceId, audit_actions};
use forge_remote_policy::Names;
use forge_remote_policy::commands::{Sent, analyse};
use forge_remote_policy::rules::{Asked, Attempt, Line, Verdict};

use super::place;
use crate::api::areas::{Remote, RemoteState};
use crate::api::audit_value::audit_value;
use crate::api::terminal::exec_command;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

fn grantee(names: &Names, g: Grantee) -> Named {
    let (kind, id) = match g {
        Grantee::User(u) => ("user", u.to_string()),
        Grantee::Group(x) => ("group", x.to_string()),
    };

    Named { kind: kind.into(), id, name: names.grantee(g) }
}

fn view(r: &RemoteRule, names: &Names) -> Rule {
    let accounts = match &r.accounts {
        RuleAccounts::Named(list) => list.clone(),
        RuleAccounts::Any | RuleAccounts::Privileged => Vec::new(),
    };

    Rule {
        id: r.id.to_string(),
        name: r.name.clone(),
        enabled: r.enabled,
        scope: place(names, &r.scope),
        protected_only: r.protected_only,
        who: r.who.iter().map(|g| grantee(names, *g)).collect(),
        accounts,
        privileged_accounts: r.accounts == RuleAccounts::Privileged,
        hours: r.hours.clone().map(Into::into),
        matches: r.matches.clone().into(),
        result: r.result.as_str().to_owned(),
        approvers: r.approvers,
        approver_group: r.approver_group.map(|g| grantee(names, Grantee::Group(g))),
        keep_output: r.keep_output,
        created_by: r.created_by.clone(),
        created_at: r.created_at.0,
        updated_at: r.updated_at.0,
    }
}

fn trimmed(list: Vec<String>) -> Vec<String> {
    list.into_iter().map(|x| x.trim().to_owned()).filter(|x| !x.is_empty()).collect()
}

/// The rule a request describes. `old`: the one it replaces.
async fn read(
    state: &Remote,
    caller: &Caller,
    workspace: WorkspaceId,
    req: NewRule,
    old: Option<&RemoteRule>,
) -> ApiResult<RemoteRule> {
    let scope = match &req.scope {
        Some(s) => s.parse().map_err(ApiError::bad_request)?,
        None => EntityRef::workspace(workspace),
    };

    caller.authorize(Action::RemoteRules, scope.clone()).await?;
    let mut who = Vec::new();

    for u in &req.users {
        who.push(Grantee::User(state.directory.find_user(u).await?));
    }

    for g in &req.groups {
        who.push(Grantee::Group(state.directory.find_group(g).await?));
    }

    let accounts = match (req.privileged_accounts, trimmed(req.accounts)) {
        (false, a) if a.is_empty() => RuleAccounts::Any,
        (false, a) => RuleAccounts::Named(a),
        (true, a) if a.is_empty() => RuleAccounts::Privileged,
        (true, _) => return Err(ApiError::bad_request("give `accounts` or `privileged_accounts`, not both")),
    };

    let result = RuleResult::parse(&req.result)
        .ok_or_else(|| ApiError::bad_request("result: `allow`, `reason`, `approve` or `block`"))?;

    let approver_group = match &req.approver_group {
        Some(g) => Some(state.directory.find_group(g).await?),
        None => None,
    };

    let now = state.clock.now();

    Ok(RemoteRule {
        id: old.map_or_else(RemoteRuleId::new, |o| o.id),
        workspace_id: workspace,
        name: req.name.trim().to_owned(),
        enabled: req.enabled,
        scope,
        protected_only: req.protected_only,
        who,
        accounts,
        hours: req.hours.map(TryInto::try_into).transpose()?,
        matches: req.matches.into(),
        result,
        approvers: req.approvers.unwrap_or(u8::from(result == RuleResult::Approve)),
        approver_group,
        keep_output: req.keep_output,
        created_by: old.map_or_else(|| caller.principal().to_string(), |o| o.created_by.clone()),
        created_at: old.map_or(now, |o| o.created_at),
        updated_at: now,
    })
}

/// `GET /remote-access/rules`: those at scopes where the caller has
/// `user.manage`.
pub async fn list_rules(State(state): State<RemoteState>, caller: Caller, Ws(ws): Ws) -> ApiResult<Json<Vec<Rule>>> {
    let rules = state.rules.list(ws).await?;
    let allowed = caller.can_many(Action::UserManage, rules.iter().map(|r| r.scope.clone()).collect()).await;
    let names = state.directory.names().await?;

    Ok(Json(rules.iter().zip(allowed).filter(|(_, ok)| *ok).map(|(r, _)| view(r, &names)).collect()))
}

/// `POST /remote-access/rules` (`remote.rules` on the scope, MFA).
pub async fn create_rule(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::remote_rules::NewRule>,
) -> ApiResult<(StatusCode, Json<Rule>)> {
    let rule = read(&state, &caller, ws, req, None).await?;
    state.rules.add(ws, std::slice::from_ref(&rule)).await?;
    let created = view(&rule, &state.directory.names().await?);
    caller.audit(audit_actions::REMOTE_RULE_CREATE, &rule.scope, Some(ws), audit_value(&created)).await;

    Ok((StatusCode::CREATED, Json(created)))
}

/// `POST /remote-access/rules/examples` (`remote.rules` on the workspace,
/// MFA): adds the example rules, all switched off.
pub async fn add_example_rules(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
) -> ApiResult<Json<Vec<Rule>>> {
    let scope = EntityRef::workspace(ws);
    caller.authorize(Action::RemoteRules, scope.clone()).await?;
    let new = state.rules.add_examples(ws, &caller.principal().to_string()).await?;
    let names = state.directory.names().await?;
    let new: Vec<Rule> = new.iter().map(|r| view(r, &names)).collect();

    for r in &new {
        caller.audit(audit_actions::REMOTE_RULE_CREATE, &scope, Some(ws), audit_value(r)).await;
    }

    Ok(Json(new))
}

/// `PUT /remote-access/rules/{id}` (`remote.rules` on the old and the new
/// scope, MFA).
pub async fn update_rule(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<RemoteRuleId>,
    Json(req): Json<forge_api_types::remote_rules::NewRule>,
) -> ApiResult<Json<Rule>> {
    let old = state.rules.get(id).await?;
    caller.authorize(Action::RemoteRules, old.scope.clone()).await?;
    let rule = read(&state, &caller, old.workspace_id, req, Some(&old)).await?;
    state.rules.save(&rule).await?;
    let names = state.directory.names().await?;
    let changed = Changed { from: view(&old, &names), to: view(&rule, &names) };
    let workspace = Some(rule.workspace_id);
    caller.audit(audit_actions::REMOTE_RULE_UPDATE, &rule.scope, workspace, audit_value(&changed)).await;

    Ok(Json(changed.to))
}

#[derive(Debug, serde::Serialize)]
struct Changed<T> {
    from: T,
    to: T,
}

/// `DELETE /remote-access/rules/{id}` (`remote.rules` on the scope, MFA).
pub async fn remove_rule(
    State(state): State<RemoteState>,
    caller: Caller,
    Path(id): Path<RemoteRuleId>,
) -> ApiResult<StatusCode> {
    let rule = state.rules.get(id).await?;
    caller.authorize(Action::RemoteRules, rule.scope.clone()).await?;
    state.rules.remove(id).await?;
    let gone = view(&rule, &state.directory.names().await?);
    let workspace = Some(rule.workspace_id);
    caller.audit(audit_actions::REMOTE_RULE_DELETE, &rule.scope, workspace, audit_value(&gone)).await;

    Ok(StatusCode::NO_CONTENT)
}

fn tested(v: Verdict, programs: Vec<String>) -> Tested {
    Tested {
        result: v.result.as_str().to_owned(),
        approvers: v.needs.iter().map(|n| n.approvers).max().unwrap_or(0),
        reason_required: v.reason,
        unknown: v.unknown.map(str::to_owned),
        matched: v
            .matched
            .into_iter()
            .map(|m| MatchedRule { id: m.id.to_string(), name: m.name, result: m.result.as_str().to_owned() })
            .collect(),
        programs,
    }
}

/// `POST /remote-access/rules/test` (`user.manage` on the node): what the
/// rules say about a command or shell. Nothing runs.
pub async fn test_rules(
    State(state): State<RemoteState>,
    caller: Caller,
    Json(req): Json<forge_api_types::remote_rules::TestRules>,
) -> ApiResult<Json<Tested>> {
    let server = req.server_id.parse().map_err(|_| ApiError::bad_request("server_id is not an id"))?;
    caller.authorize(Action::UserManage, EntityRef::server(server)).await?;

    let user = match &req.user {
        Some(u) => state.directory.find_user(u).await?,
        None => caller.session.user.id,
    };

    let text = match (req.shell, req.argv.is_some() || req.command.is_some()) {
        (true, false) => None,
        (false, true) => Some(exec_command(req.argv.clone(), req.command.clone()).map_err(ApiError::bad_request)?),
        _ => return Err(ApiError::bad_request("give one of `argv`, `command` and `shell`")),
    };

    let analysis = text.as_deref().map(|t| analyse(req.argv.as_deref().map_or(Sent::Line(t), Sent::Words)));
    let line = text.as_deref().zip(analysis.as_ref()).map(|(text, analysis)| Line { text, analysis });
    let attempt = match (req.container, line) {
        (true, line) => Attempt::Container(line),
        (false, Some(line)) => Attempt::Command(line),
        (false, None) => Attempt::Shell,
    };

    let asked = Asked {
        user,
        workspace: state.nodes.node(server).await?.workspace_id,
        server,
        account: if req.container { "" } else { req.account.trim() },
        attempt,
    };
    let verdict =
        if req.all_rules { state.rules.judge_by_all(&asked).await? } else { state.rules.judge(&asked).await? };
    let programs = analysis.map_or_else(Vec::new, |a| a.parts.into_iter().map(|p| p.program).collect());

    Ok(Json(tested(verdict, programs)))
}

const fn times_view(t: Times) -> ApprovalTimes {
    ApprovalTimes { answer_minutes: t.answer_minutes, use_minutes: t.use_minutes }
}

/// `GET /remote-access/approval-times`: how long requests wait.
pub async fn get_approval_times(State(state): State<RemoteState>, _caller: Caller) -> ApiResult<Json<ApprovalTimes>> {
    Ok(Json(times_view(state.approvals.times().await?)))
}

/// `PUT /remote-access/approval-times` (`remote.rules` on the workspace, MFA).
pub async fn set_approval_times(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(ws): Ws,
    Json(req): Json<forge_api_types::remote_rules::ApprovalTimes>,
) -> ApiResult<Json<ApprovalTimes>> {
    let scope = EntityRef::workspace(ws);
    caller.authorize(Action::RemoteRules, scope.clone()).await?;
    let from = times_view(state.approvals.times().await?);
    state.approvals.set_times(Times { answer_minutes: req.answer_minutes, use_minutes: req.use_minutes }).await?;
    let details = audit_value(&Changed { from, to: req });
    caller.audit(audit_actions::REMOTE_APPROVAL_TIMES_UPDATE, &scope, Some(ws), details).await;

    Ok(Json(req))
}
