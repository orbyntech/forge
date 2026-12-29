//! What became of the release before, after a rollout failed.

use std::time::Duration;

use forge_core::deploy::{DeploymentKind, DeploymentState};
use forge_core::{DeploymentId, JobId, ServiceId};
use serde::Deserialize;
use serde_json::Value;

use crate::api::Api;
use crate::error::{CliError, Exit, Result};

/// Most deployments looked through: the rollback is among the newest.
const LOOKED_AT: u32 = 20;

/// What this needs of a deployment.
#[derive(Debug, Clone, Deserialize)]
struct Rollout {
    id: DeploymentId,
    service_id: ServiceId,
    #[serde(default)]
    job_id: Option<JobId>,
    kind: DeploymentKind,
    release_number: i64,
    from_release: i64,
    state: DeploymentState,
    #[serde(default)]
    error: Option<String>,
}

/// Adds to `e`, the failure of one of the jobs `ids`, what the automatic
/// rollback of `service` did; waits for that one at most `wait`.
pub(crate) async fn with_rollback(
    api: &mut Api,
    service: &str,
    ids: &[String],
    e: CliError,
    wait: Duration,
) -> CliError {
    if e.exit != Exit::JobFailed {
        return e;
    }

    // The deploy's own error is the one to report: without an answer, alone.
    let Ok(list) = newest(api, service).await else { return e };
    let mine = |d: &&Rollout| d.job_id.is_some_and(|j| ids.contains(&j.to_string()));

    match list.iter().find(mine) {
        Some(failed) => add(api, failed, e, wait).await,
        None => e,
    }
}

/// The same for the deployment `failed`, as the server shows it.
pub(super) async fn after(api: &mut Api, failed: &Value, e: CliError, wait: Duration) -> CliError {
    match Rollout::deserialize(failed) {
        Ok(d) => add(api, &d, e, wait).await,
        Err(_) => e,
    }
}

async fn add(api: &mut Api, failed: &Rollout, mut e: CliError, wait: Duration) -> CliError {
    if let Ok(Some(line)) = outcome(api, failed, wait).await {
        e.message = format!("{}. {line}", e.message.trim_end_matches('.'));
    }

    e
}

async fn newest(api: &mut Api, service: &str) -> Result<Vec<Rollout>> {
    let path = format!("/api/v1/services/{}/deployments?limit={LOOKED_AT}", crate::encode::enc(service));

    Ok(serde_json::from_value(api.get(&path).await?)?)
}

/// The rollback that `failed` started, in a list with the newest first.
fn started_by<'a>(list: &'a [Rollout], failed: &Rollout) -> Option<&'a Rollout> {
    let at = list.iter().position(|d| d.id == failed.id)?;
    let back = |d: &&Rollout| d.kind == DeploymentKind::AutoRollback && d.release_number == failed.from_release;

    list[..at].iter().rev().find(back)
}

/// One line for a rollback that ended, or that still runs.
fn describe(back: &Rollout) -> String {
    let release = back.release_number;

    if back.state == DeploymentState::Succeeded {
        return format!("Rolled back: release {release} is live again");
    }

    if back.state.active() {
        return format!("Rolling back to release {release}: follow it with `forge deploy status {} --follow`", back.id);
    }

    let why = back.error.as_deref().unwrap_or("see `forge deploy history`");

    format!("The rollback to release {release} did not succeed either: {why}")
}

async fn outcome(api: &mut Api, failed: &Rollout, wait: Duration) -> Result<Option<String>> {
    if failed.state != DeploymentState::RolledBack {
        return Ok(None);
    }

    let list = newest(api, &failed.service_id.to_string()).await?;
    let Some(back) = started_by(&list, failed) else { return Ok(None) };

    // Still running when the time is up: that is what it says then.
    let ended = tokio::time::timeout(wait, ended(api, back)).await;

    Ok(Some(match ended {
        Ok(done) => describe(&done?),
        Err(_) => describe(back),
    }))
}

/// `back` once it has ended.
async fn ended(api: &mut Api, back: &Rollout) -> Result<Rollout> {
    let mut now = back.clone();

    while now.state.active() {
        tokio::time::sleep(Duration::from_secs(1)).await;
        now = serde_json::from_value(api.get(&format!("/api/v1/deployments/{}", back.id)).await?)?;
    }

    Ok(now)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: DeploymentKind, release: i64, state: DeploymentState) -> Rollout {
        Rollout {
            id: DeploymentId::new(),
            service_id: ServiceId::new(),
            job_id: None,
            kind,
            release_number: release,
            from_release: 1,
            state,
            error: None,
        }
    }

    #[test]
    fn the_rollback_is_the_first_one_after_the_failure() {
        let back = |state| row(DeploymentKind::AutoRollback, 1, state);
        let failed = |release| row(DeploymentKind::Apply, release, DeploymentState::RolledBack);
        let list = [
            back(DeploymentState::Running),
            failed(3),
            back(DeploymentState::Succeeded),
            failed(2),
            back(DeploymentState::Succeeded),
        ];

        assert_eq!(started_by(&list, &list[3]).unwrap().id, list[2].id);
        assert!(started_by(&list[3..], &list[3]).is_none(), "one before it is another");
    }

    #[test]
    fn it_says_how_the_rollback_ended() {
        let said = |state| describe(&row(DeploymentKind::AutoRollback, 1, state));

        assert_eq!(said(DeploymentState::Succeeded), "Rolled back: release 1 is live again");
        assert!(said(DeploymentState::Failed).contains("did not succeed either"));
        assert!(said(DeploymentState::Running).contains("--follow"));
    }
}
