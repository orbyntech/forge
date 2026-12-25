//! Automatic agent updates (D-071): the platform-wide setting, its weekly
//! UTC window, and the loop that starts one rollout per version, as the
//! person who saved the setting.

use forge_api_types::agent_update::{default_batch, default_end, default_start};
use forge_core::model::{AuditOutcome, User};
use forge_core::node_jobs::AppliedBy;
use forge_core::{DomainError, Timestamp};
use serde::{Deserialize, Serialize};
use serde_json::json;
use tokio::sync::watch;

use super::AgentUpdates;
use super::rollout::RolloutOrigin;
use super::service::is_denial;
use crate::error::{NodesError, NodesResult};
use crate::jobs::agent_rollout::{KIND as ROLLOUT, MAX_BATCH};
use crate::jobs::agent_update::active_jobs;
use crate::packages::RunAs;

/// Setting key of the auto-update configuration (managed here only).
pub const AUTO_KEY: &str = "agents.auto_update";
const DAYS: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];

/// How long automatic rollouts may rely on the MFA-verified session that
/// saved the setting (90 days). After that the setting is saved again.
pub const AUTO_MFA_MAX_AGE_MS: i64 = 90 * 86_400_000;

/// Automatic agent updates (off by default), inside a weekly UTC window.
#[derive(Debug, Clone, Serialize, Deserialize)]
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
    pub enabled_by: Option<AppliedBy>,
    /// The last version an automatic rollout was started for (one try per version).
    #[serde(default)]
    pub last_target: Option<String>,
    #[serde(default)]
    pub last_job: Option<String>,
    #[serde(default)]
    pub last_error: Option<String>,
}

/// The setting before anyone saved it: off, with the window and batch size
/// that a save without them would get.
impl Default for AutoUpdate {
    fn default() -> Self {
        Self {
            enabled: false,
            days: Vec::new(),
            start: default_start(),
            end: default_end(),
            batch: default_batch(),
            enabled_by: None,
            last_target: None,
            last_job: None,
            last_error: None,
        }
    }
}

/// A change to the setting, as saved by a person.
#[derive(Debug, Clone)]
pub struct AutoUpdateChange {
    pub enabled: bool,
    pub days: Vec<String>,
    pub start: String,
    pub end: String,
    pub batch: usize,
}

fn minutes(hhmm: &str) -> Option<u32> {
    let (h, m) = hhmm.split_once(':')?;
    let (h, m): (u32, u32) = (h.parse().ok()?, m.parse().ok()?);

    (h < 24 && m < 60 && hhmm.len() == 5).then_some(h * 60 + m)
}

impl AutoUpdate {
    /// Checks the window, the days and the batch size.
    pub fn validate(&self) -> NodesResult<()> {
        let (Some(s), Some(e)) = (minutes(&self.start), minutes(&self.end)) else {
            return Err(NodesError::bad_request("start and end: HH:MM (UTC)"));
        };

        if s == e {
            return Err(NodesError::bad_request("the window needs a length: start and end differ"));
        }

        if let Some(d) = self.days.iter().find(|d| !DAYS.contains(&d.as_str())) {
            return Err(NodesError::bad_request(format!("unknown day `{d}`: mon, tue, wed, thu, fri, sat or sun")));
        }

        if self.batch == 0 || self.batch > MAX_BATCH {
            return Err(NodesError::bad_request("batch: 1 to 100 nodes"));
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

/// Why automatic rollouts may not run as `by` at `now`: the person is gone
/// or disabled, or the MFA-verified session that saved the setting is older
/// than [`AUTO_MFA_MAX_AGE_MS`].
#[must_use]
pub fn auto_refusal(user: Option<&User>, by: &AppliedBy, now: Timestamp) -> Option<String> {
    match user {
        None => Some(format!("{} no longer exists: save the setting again as someone else", by.principal)),
        Some(u) if u.disabled => Some(format!("{} is disabled: save the setting again as someone else", by.principal)),
        _ if now.0.saturating_sub(by.at.0) > AUTO_MFA_MAX_AGE_MS => {
            Some("the setting was saved more than 90 days ago: save it again from an MFA-verified session".into())
        }
        _ => None,
    }
}

impl AgentUpdates {
    /// The setting; off when unset or unreadable.
    pub async fn load_auto(&self) -> NodesResult<AutoUpdate> {
        // A value that no longer parses reads as "off", as it always has: the
        // next save replaces it.
        Ok(self
            .settings
            .all_settings()
            .await?
            .into_iter()
            .find(|(k, _)| k == AUTO_KEY)
            .and_then(|(_, v)| serde_json::from_str(&v).ok())
            .unwrap_or_default())
    }

    /// Saves the setting as is.
    pub async fn save_auto(&self, a: &AutoUpdate) -> NodesResult<()> {
        let v = serde_json::to_string(a).map_err(DomainError::internal)?;
        self.settings.put_setting(AUTO_KEY, &v, self.clock.now()).await?;

        Ok(())
    }

    /// Applies `change` saved by `who` (already authorized, MFA-verified):
    /// rollouts then run as `who` for at most [`AUTO_MFA_MAX_AGE_MS`].
    pub async fn put_auto(&self, change: AutoUpdateChange, who: RunAs) -> NodesResult<AutoUpdate> {
        let mut a = self.load_auto().await?;
        a.enabled = change.enabled;
        a.days = change.days.iter().map(|d| d.trim().to_ascii_lowercase()).collect();
        a.start = change.start;
        a.end = change.end;
        a.batch = change.batch;
        a.validate()?;
        a.enabled_by =
            change.enabled.then(|| AppliedBy { principal: who.principal, context: who.context, at: self.clock.now() });

        // Saving again (with fresh MFA) clears the last refusal.
        if a.enabled {
            a.last_error = None;
        }

        self.save_auto(&a).await?;

        Ok(a)
    }

    /// Starts an automatic rollout when it is on, inside its window, and the
    /// nodes are behind this control plane's version. One rollout per
    /// version: once one started, a person looks before the next try. A
    /// refused or failed submit is not counted and is tried again on the next
    /// tick in the window. Rollouts run as the person who saved the setting,
    /// and only while that person is enabled and their MFA is at most 90
    /// days old.
    pub async fn auto_tick(&self) -> NodesResult<()> {
        let a = self.load_auto().await?;
        let target = self.target();
        let now = self.clock.now();
        if !a.enabled || a.last_target.as_deref() == Some(target) || !a.in_window(now.0) {
            return Ok(());
        }

        let Some(by) = a.enabled_by.clone() else { return Ok(()) };
        let ids = self.outdated_ids().await?;
        if ids.is_empty() || !active_jobs(&*self.job_records, ROLLOUT).await?.is_empty() {
            return Ok(());
        }

        let who = by.principal.to_string();
        let forge_core::Principal::User(uid) = &by.principal;

        let user = match self.users.get_user(*uid).await {
            Ok(u) => Some(u),
            Err(DomainError::NotFound(_)) => None,
            Err(e) => return Err(e.into()),
        };

        let (last_target, last_job, last_error) = if let Some(why) = auto_refusal(user.as_ref(), &by, now) {
            self.audit_system(
                forge_core::audit_actions::AGENT_AUTO_UPDATE_REFUSED,
                AuditOutcome::Denied,
                json!({ "as": who, "target": target, "reason": why }),
            )
            .await;
            (a.last_target.clone(), a.last_job.clone(), Some(why))
        } else {
            let run_as = RunAs { principal: by.principal.clone(), context: by.context };

            match self.submit_rollout(ids.clone(), a.batch, run_as, RolloutOrigin::Auto).await {
                Ok(job) => {
                    self.audit_system(
                        forge_core::audit_actions::AGENT_AUTO_UPDATE_START,
                        AuditOutcome::Success,
                        json!({ "as": who, "job": job.id, "nodes": ids.len(), "batch": a.batch, "target": target }),
                    )
                    .await;

                    // One rollout per version: after it, a person looks before the next try.
                    (Some(target.to_owned()), Some(job.id.to_string()), None)
                }
                Err(e) => {
                    let outcome = if is_denial(&e) { AuditOutcome::Denied } else { AuditOutcome::Failure };
                    let message = (self.error_message)(e);

                    self.audit_system(
                        forge_core::audit_actions::AGENT_AUTO_UPDATE_FAILED,
                        outcome,
                        json!({ "as": who, "target": target, "error": message }),
                    )
                    .await;

                    // Not recorded as tried: the next tick in the window tries again.
                    (a.last_target.clone(), a.last_job.clone(), Some(message))
                }
            }
        };

        // Re-read so a setting saved meanwhile is kept; only the outcome is ours.
        let mut fresh = self.load_auto().await?;
        fresh.last_target = last_target;
        fresh.last_job = last_job;

        if fresh.enabled_by.as_ref().map(|b| b.at) == Some(by.at) {
            fresh.last_error = last_error;
        }

        self.save_auto(&fresh).await
    }

    /// The background loop: a tick every five minutes until `shutdown`
    /// changes; a failed tick is logged and skipped.
    pub async fn run(&self, mut shutdown: watch::Receiver<bool>) {
        let mut tick = tokio::time::interval(std::time::Duration::from_secs(300));

        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = shutdown.changed() => return,
            }

            if let Err(e) = self.auto_tick().await {
                tracing::warn!(error = %(self.error_message)(e), "automatic agent update");
            }
        }
    }
}
