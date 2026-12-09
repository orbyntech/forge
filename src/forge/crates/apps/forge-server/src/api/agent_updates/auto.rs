//! The automatic update setting (`GET|PUT /agents/auto-update`) and its loop.

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use forge_api_types::agent_update::{default_batch, default_end, default_start};
use forge_core::{Action, EntityKind, EntityRef};
use serde::Deserialize;
use serde_json::{Value, json};

use super::rollout::{outdated_ids, submit_rollout};
use super::target_version;
use crate::api::areas::NodesState;
use crate::auth::Caller;
use crate::error::{ApiError, ApiResult};
use crate::jobs::agent_update::active_jobs;

/// Setting key of the auto-update configuration (managed here only).
pub const AUTO_KEY: &str = "agents.auto_update";
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// Automatic agent updates (off by default), inside a weekly UTC window.
#[derive(Debug, Clone, Default, serde::Serialize, Deserialize)]
pub struct AutoUpdate {
    pub enabled: bool,
    /// Weekdays (`mon`…`sun`); empty: every day.
    #[serde(default)]
    pub days: Vec<String>,
    /// Window start and end, `HH:MM` UTC; the end may be past midnight.
    #[serde(default = "default_start")]
    pub start: String,
    #[serde(default = "default_end")]
    pub end: String,
    /// Nodes per batch (the first is the canary).
    #[serde(default = "default_batch")]
    pub batch: usize,
    /// Who turned it on: rollouts run as this person (re-authorized).
    #[serde(default)]
    pub enabled_by: Option<crate::api::fabric_reconcile::AppliedBy>,
    /// The last version an automatic rollout was started for (one try per version).
    #[serde(default)]
    pub last_target: Option<String>,
    #[serde(default)]
    pub last_job: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
}

fn minutes(hhmm: &str) -> Option<u32> {
    let (h, m) = hhmm.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);

    (h < 24 && m < 60 && hhmm.len() == 5).then_some(h * 60 + m)
}

impl AutoUpdate {
    pub(super) fn validate(&self) -> Result<(), String> {
        let (Some(s), Some(e)) = (minutes(&self.start), minutes(&self.end)) else {
            return Err("start and end: HH:MM (UTC)".into());
        };

        if s == e {
            return Err("the window needs a length: start and end differ".into());
        }

        if let Some(d) = self.days.iter().find(|d| !DAYS.contains(&d.as_str())) {
            return Err(format!("unknown day `{d}`: mon, tue, wed, thu, fri, sat or sun"));
        }

        if self.batch == 0 || self.batch > crate::jobs::agent_rollout::MAX_BATCH {
            return Err("batch: 1 to 100 nodes".into());
        }

        Ok(())
    }

    /// Whether `now_ms` (epoch ms) is inside the window (UTC).
    #[must_use]
    pub fn in_window(&self, now_ms: i64) -> bool {
        let (Some(s), Some(e)) = (minutes(&self.start), minutes(&self.end)) else { return false };
        let mins_of_week = |ms: i64| {
            let days = ms.div_euclid(86_400_000);

            // 1970-01-01 was a Thursday (index 3 from Monday).
            let weekday = usize::try_from((days + 3).rem_euclid(7)).unwrap_or(0);
            let m = u32::try_from(ms.rem_euclid(86_400_000) / 60_000).unwrap_or(0);
            (weekday, m)
        };
        let (wd, m) = mins_of_week(now_ms);
        let day_ok = |d: usize| self.days.is_empty() || self.days.iter().any(|x| x == DAYS[d]);

        if s < e {
            day_ok(wd) && (s..e).contains(&m)
        } else {
            // Past midnight: the window belongs to the day it started.
            (m >= s && day_ok(wd)) || (m < e && day_ok((wd + 6) % 7))
        }
    }
}

pub(super) async fn load_auto(state: &NodesState) -> ApiResult<AutoUpdate> {
    Ok(state
        .settings
        .all_settings()
        .await?
        .into_iter()
        .find(|(k, _)| k == AUTO_KEY)
        .and_then(|(_, v)| serde_json::from_str(&v).ok())
        .unwrap_or_default())
}

pub(super) async fn save_auto(state: &NodesState, a: &AutoUpdate) -> ApiResult<()> {
    let v = serde_json::to_string(a).map_err(forge_core::DomainError::internal)?;
    state.settings.put_setting(AUTO_KEY, &v, state.clock.now()).await?;

    Ok(())
}

/// How long automatic rollouts may rely on the MFA-verified session that
/// saved the setting (90 days). After that the setting is saved again.
pub const AUTO_MFA_MAX_AGE_MS: i64 = 90 * 86_400_000;

fn auto_view(a: &AutoUpdate) -> Value {
    json!({
        "enabled": a.enabled, "days": a.days, "start": a.start, "end": a.end, "batch": a.batch,
        "enabled_by": a.enabled_by.as_ref().map(|b| b.principal.to_string()),
        "enabled_at": a.enabled_by.as_ref().map(|b| b.at.0),
        "expires_at": a.enabled_by.as_ref().map(|b| b.at.0.saturating_add(AUTO_MFA_MAX_AGE_MS)),
        "last_target": a.last_target, "last_job": a.last_job, "last_error": a.last_error,
        "timezone": "UTC",
    })
}

/// `GET /agents/auto-update`.
pub async fn auto_get(
    State(state): State<NodesState>,
    caller: Caller,
    crate::auth::Ws(ws): crate::auth::Ws,
) -> ApiResult<Json<Value>> {
    caller.authorize(Action::View, EntityRef::new(EntityKind::Workspace, ws)).await?;
    Ok(Json(auto_view(&load_auto(&state).await?)))
}

/// `PUT /agents/auto-update`: `system.update` on the platform (the setting
/// covers every node), and an MFA-verified session. Rollouts then run as
/// this person for at most [`AUTO_MFA_MAX_AGE_MS`]; saving again renews it.
pub async fn auto_put(
    State(state): State<NodesState>,
    caller: Caller,
    Json(req): Json<forge_api_types::agent_update::AutoUpdateInput>,
) -> ApiResult<Json<Value>> {
    let platform = EntityRef::platform();

    if state.config.mfa_required() && !caller.ctx().mfa {
        caller.audit_denied(forge_core::audit_actions::AGENT_AUTO_UPDATE_UPDATE, &platform, None, "MFA required").await;
        return Err(ApiError::step_up_required("changing automatic agent updates needs an MFA-verified session"));
    }

    caller.authorize(Action::SystemUpdate, platform.clone()).await?;
    let mut a = load_auto(&state).await?;
    a.enabled = req.enabled;
    a.days = req.days.iter().map(|d| d.trim().to_ascii_lowercase()).collect();
    a.start = req.start;
    a.end = req.end;
    a.batch = req.batch;
    a.validate().map_err(ApiError::bad_request)?;
    a.enabled_by = req.enabled.then(|| crate::api::fabric_reconcile::AppliedBy {
        principal: caller.principal(),
        context: caller.ctx(),
        at: state.clock.now(),
    });

    // Saving again (with fresh MFA) clears the last refusal.
    if a.enabled {
        a.last_error = None;
    }

    save_auto(&state, &a).await?;
    caller
        .audit(
            forge_core::audit_actions::AGENT_AUTO_UPDATE_UPDATE,
            &platform,
            None,
            json!({ "enabled": a.enabled, "days": a.days, "start": a.start, "end": a.end, "batch": a.batch }),
        )
        .await;

    Ok(Json(auto_view(&a)))
}

/// Starts an automatic rollout when it is on, inside its window, and the
/// nodes are behind this control plane's version. One rollout per version:
/// once one started, a person looks before the next try. A refused or failed
/// submit is not counted and is tried again on the next tick in the window.
/// Rollouts run as the person who saved the setting, and only while that
/// person is enabled and their MFA is at most 90 days old.
pub(crate) async fn auto_run(state: NodesState, mut shutdown: tokio::sync::watch::Receiver<bool>) {
    let mut tick = tokio::time::interval(std::time::Duration::from_secs(300));

    loop {
        tokio::select! {
            _ = tick.tick() => {}
            _ = shutdown.changed() => return,
        }

        if let Err(e) = auto_tick(&state).await {
            tracing::warn!(error = %e.message, "automatic agent update");
        }
    }
}

/// Why automatic rollouts may not run as `by` at `now`: the person is gone
/// or disabled, or the MFA-verified session that saved the setting is older
/// than [`AUTO_MFA_MAX_AGE_MS`].
pub(super) fn auto_refusal(
    user: Option<&forge_core::model::User>,
    by: &crate::api::fabric_reconcile::AppliedBy,
    now: forge_core::Timestamp,
) -> Option<String> {
    match user {
        None => Some(format!("{} no longer exists: save the setting again as someone else", by.principal)),
        Some(u) if u.disabled => Some(format!("{} is disabled: save the setting again as someone else", by.principal)),
        _ if now.0.saturating_sub(by.at.0) > AUTO_MFA_MAX_AGE_MS => {
            Some("the setting was saved more than 90 days ago: save it again from an MFA-verified session".into())
        }
        _ => None,
    }
}

pub(super) async fn auto_tick(state: &NodesState) -> ApiResult<()> {
    use forge_core::model::AuditOutcome;
    let a = load_auto(state).await?;
    let target = target_version(state);
    let now = state.clock.now();
    if !a.enabled || a.last_target.as_deref() == Some(target) || !a.in_window(now.0) {
        return Ok(());
    }

    let Some(by) = a.enabled_by.clone() else { return Ok(()) };
    let ids = outdated_ids(state).await?;
    if ids.is_empty() || !active_jobs(&*state.job_records, crate::jobs::agent_rollout::KIND).await?.is_empty() {
        return Ok(());
    }

    let who = by.principal.to_string();
    let forge_core::Principal::User(uid) = &by.principal;

    let user = match state.users.get_user(*uid).await {
        Ok(u) => Some(u),
        Err(forge_core::DomainError::NotFound(_)) => None,
        Err(e) => return Err(e.into()),
    };

    let (last_target, last_job, last_error) = if let Some(why) = auto_refusal(user.as_ref(), &by, now) {
        state
            .audit_system_outcome(
                forge_core::audit_actions::AGENT_AUTO_UPDATE_REFUSED,
                AuditOutcome::Denied,
                json!({ "as": who, "target": target, "reason": why }),
            )
            .await;
        (a.last_target.clone(), a.last_job.clone(), Some(why))
    } else {
        match submit_rollout(state, ids.clone(), a.batch, by.principal, by.context, "auto").await {
            Ok(job) => {
                state
                    .audit_system(
                        forge_core::audit_actions::AGENT_AUTO_UPDATE_START,
                        json!({ "as": who, "job": job.id, "nodes": ids.len(), "batch": a.batch, "target": target }),
                    )
                    .await;

                // One rollout per version: after it, a person looks before the next try.
                (Some(target.to_owned()), Some(job.id.to_string()), None)
            }
            Err(e) => {
                let outcome = if matches!(e.status, StatusCode::FORBIDDEN | StatusCode::UNAUTHORIZED) {
                    AuditOutcome::Denied
                } else {
                    AuditOutcome::Failure
                };

                state
                    .audit_system_outcome(
                        forge_core::audit_actions::AGENT_AUTO_UPDATE_FAILED,
                        outcome,
                        json!({ "as": who, "target": target, "error": e.message }),
                    )
                    .await;

                // Not recorded as tried: the next tick in the window tries again.
                (a.last_target.clone(), a.last_job.clone(), Some(e.message))
            }
        }
    };

    // Re-read so a setting saved meanwhile is kept; only the outcome is ours.
    let mut fresh = load_auto(state).await?;
    fresh.last_target = last_target;
    fresh.last_job = last_job;

    if fresh.enabled_by.as_ref().map(|b| b.at) == Some(by.at) {
        fresh.last_error = last_error;
    }

    save_auto(state, &fresh).await
}
