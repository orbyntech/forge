//! Deploys that follow the service's release strategy (D-313): the setting,
//! and the rollout **Deploy** and a webhook start when it applies.

use axum::Json;
use axum::extract::{Path, State};
use forge_catalog::deploy::RolloutChoice;
use forge_core::deploy::DeploymentKind;
use forge_core::deploy_feed::DeploySource;
use forge_core::model::{Job, Service};
use forge_core::{Action, ServiceId};
use serde_json::json;

use crate::api::areas::WorkloadsState;
use crate::auth::Caller;
use crate::deploy::approvals::Privileged;
use crate::deploy::strategy::{ImageChange, Mode, Setting, StrategyView};
use crate::deploy::{Prepared, Starter, release_app};
use crate::error::{ApiError, ApiResult};
use crate::privileged_approval::Approver;

use super::*;

/// Audit action of changing the setting.
const AUDIT_STRATEGY: &str = "service.deploy_strategy";

/// Refuses `p` when it takes away a container name other services use,
/// unless `confirmed`. Services the caller may not see are only counted.
pub(crate) async fn guard_names(
    state: &WorkloadsState,
    caller: &Caller,
    p: &Prepared,
    confirmed: bool,
) -> ApiResult<()> {
    if confirmed {
        return Ok(());
    }

    match names_refusal(state, caller, p).await? {
        Some(why) => {
            Err(ApiError::new(axum::http::StatusCode::CONFLICT, crate::error_codes::CONTAINER_NAME_IN_USE, why))
        }
        None => Ok(()),
    }
}

/// Why [`guard_names`] would refuse `p`, for a plan.
pub(crate) async fn names_refusal(state: &WorkloadsState, caller: &Caller, p: &Prepared) -> ApiResult<Option<String>> {
    let Some(uses) = state.deploy.name_uses(p).await? else { return Ok(None) };
    let refs = uses.used_by.iter().map(|u| svc_ref(u.service)).collect();
    let views = caller.can_many(Action::View, refs).await;
    let seen: Vec<ServiceId> = uses.used_by.iter().zip(views).filter(|(_, ok)| *ok).map(|(u, _)| u.service).collect();

    Ok(Some(uses.refusal(|id| seen.contains(&id))))
}

/// `PUT /services/{id}/deploy-strategy`: whether ordinary deploys follow the
/// release strategy, and which one (`deploy` on the service).
pub async fn set_strategy(
    State(state): State<WorkloadsState>,
    caller: Caller,
    Path(id): Path<ServiceId>,
    Json(input): Json<forge_api_types::deployment::StrategyInput>,
) -> ApiResult<Json<StrategyView>> {
    let app = load_own(&state, id).await?;
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;

    let picked = RolloutChoice {
        strategy: input.strategy,
        startup_timeout_secs: input.startup_timeout_secs,
        stabilization_secs: input.stabilization_secs,
        drain_secs: input.drain_secs,
    };
    picked.check().map_err(|e| ApiError::bad_request(e.to_string()))?;

    if input.follow.is_none() && picked == RolloutChoice::default() {
        return Err(ApiError::bad_request("send `follow`, `strategy` or a timing"));
    }

    if input.follow != Some(false) && state.swarm.swarm_of_environment(app.environment_id).await?.is_some() {
        return Err(ApiError::conflict("Docker Swarm updates this service; it has its own update settings"));
    }

    let stored = state.deploy.strategy_setting(app.id).await?;

    let mode = match input.follow {
        Some(true) => Mode::On,
        Some(false) => Mode::Off,
        None => stored.mode,
    };

    // A confirmation counts until the switch is set again.
    let confirmed = input.allow_name_change || (input.follow.is_none() && stored.allow_name_change);
    let setting = Setting { mode, allow_name_change: mode != Mode::Off && confirmed, choice: picked.or(stored.choice) };

    // Checked now, so the webhook that comes first does not find out.
    if state.deploy.follows_in(&app, mode).await? {
        let p = state.deploy.prepare_as(&app, &ImageChange::Keep, &setting.choice, &caller.principal()).await?;
        guard_names(&state, &caller, &p, confirmed).await?;
    }

    state.deploy.set_strategy(app.id, setting).await?;
    caller
        .audit(
            AUDIT_STRATEGY,
            &svc_ref(app.id),
            Some(app.workspace_id),
            json!({
                "service": app.name, "mode": mode, "picked": setting.choice,
                "allow_name_change": setting.allow_name_change,
            }),
        )
        .await;

    Ok(Json(state.deploy.strategy_view(&app).await?))
}

/// Rolls out `app` as it is defined, with `change` to its image. Returns
/// the runtime installs it waits for, then the rollout's job, which runs
/// until the rollout has ended and fails when it does.
pub(crate) async fn roll_out(
    state: &WorkloadsState,
    caller: &Caller,
    app: &Service,
    change: &ImageChange,
    approvals: Approvals,
    source: DeploySource,
) -> ApiResult<Vec<Job>> {
    caller.authorize(Action::Deploy, svc_ref(app.id)).await?;
    state.deploy.refuse_during_rollout(app.id).await?;
    let p = state.deploy.prepare_current(app, change, &caller.principal()).await?;
    let confirmed = state.deploy.strategy_setting(app.id).await?.allow_name_change;
    guard_names(state, caller, &p, confirmed).await?;

    require_fit(state, caller, &release_app(&p.app, &p.release), &p.nodes).await?;
    let (who, approved_by) = starter(state, caller, app, &p, approvals).await?;
    let approves = approved_by.is_empty() && !who.privileged_mounts.is_empty() && caller.ctx().mfa;
    let mut jobs = install_runtimes(state, caller, &release_app(&p.app, &p.release), &p.nodes).await?;
    let d = state.deploy.start(p.clone(), DeploymentKind::Apply, &who, &state.jobs).await?;

    // This approval may stand in for a later webhook deploy.
    if let (true, Some(job)) = (approves, d.job_id) {
        let by = Approver {
            principal: caller.principal(),
            verified: caller.mfa_proof().is_some(),
            proof: caller.mfa_proof(),
            at: state.clock.now(),
        };
        state.deploy.record_approval(&p, job, &by).await?;
    }

    caller
        .audit(
            forge_core::audit_actions::SERVICE_DEPLOY,
            &ns_ref(app.environment_id),
            Some(app.workspace_id),
            json!({
                "service": app.name, "nodes": p.nodes.len(), "privileged_mounts": who.privileged_mounts,
                "runtime_installs": jobs.len(), "approved_by_jobs": approved_by, "source": source,
                "strategy": d.strategy, "release": d.release_number, "deployment_id": d.id,
            }),
        )
        .await;

    if let Some(job) = d.job_id {
        jobs.push(state.deploy.job(job).await?);
    }

    Ok(jobs)
}

/// As whom the rollout runs: the caller, or whoever approved the same
/// privileged settings earlier when `approvals` allows that. Also returns
/// those approvals, for the audit log.
async fn starter(
    state: &WorkloadsState,
    caller: &Caller,
    app: &Service,
    p: &Prepared,
    approvals: Approvals,
) -> ApiResult<(Starter, Vec<serde_json::Value>)> {
    let own = |mounts| Starter { principal: caller.principal(), context: caller.ctx(), privileged_mounts: mounts };

    let mounts = match state.deploy.privileged(p, &approval_rules(state, caller)).await? {
        Privileged::None => return Ok((own(Vec::new()), Vec::new())),
        Privileged::Approved { starter, approved_by } if approvals == Approvals::Earlier => {
            let by = approved_by
                .into_iter()
                .map(|(job, by, node)| json!({ "job": job, "by": by.to_string(), "server_id": node }))
                .collect();

            return Ok((starter, by));
        }
        Privileged::Approved { starter, .. } => starter.privileged_mounts,
        Privileged::Unapproved(mounts) => mounts,
    };

    authorize_privileged(caller, app, &mounts).await?;

    Ok((own(mounts), Vec::new()))
}
