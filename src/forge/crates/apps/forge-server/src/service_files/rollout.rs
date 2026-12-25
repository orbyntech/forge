//! A changed services file on a service that follows its release strategy
//! (D-313): the change is rolled out, never done in place.

use forge_core::deploy::DeploymentKind;
use forge_core::model::Job;
use forge_core::{DomainError, DomainResult};

use super::{Applier, ServiceFiles, Upsert};
use crate::deploy::Starter;
use crate::deploy::strategy::ImageChange;

impl ServiceFiles {
    /// Whether `u` replaces running copies of a service that follows its
    /// strategy. Refuses a change of nodes in the same step: the rollout
    /// needs the service to itself.
    pub(super) async fn rolls_out(&self, u: &Upsert) -> DomainResult<bool> {
        let replaces = !u.is_new && u.deploy_on.iter().any(|n| !u.added.contains(n));

        if !replaces || !self.deploy.follows_strategy(&u.app).await? {
            return Ok(false);
        }

        self.deploy.refuse_during_rollout(u.app.id).await?;

        if !u.added.is_empty() || !u.removed.is_empty() {
            return Err(DomainError::Conflict(format!(
                "`{}` deploys with its release strategy: change its nodes and its definition in two steps",
                u.app.name
            )));
        }

        // The new definition is not saved yet, but its names already count.
        let p = self.deploy.prepare_current(&u.app, &ImageChange::Keep, &u.app.created_by).await?;
        let confirmed = self.deploy.strategy_setting(u.app.id).await?.allow_name_change;

        match self.deploy.name_uses(&p).await? {
            // Who applies the file may not see every service it names.
            Some(uses) if !confirmed => Err(DomainError::Conflict(uses.refusal(|_| false))),
            _ => Ok(true),
        }
    }

    /// Rolls out the definition `u` just saved.
    pub(super) async fn roll_out(&self, u: &Upsert, who: &Applier, jobs: &mut Vec<Job>) -> DomainResult<()> {
        let mut mounts: Vec<String> = u.mounts.values().flatten().cloned().collect();
        mounts.sort_unstable();
        mounts.dedup();

        let starter = Starter { principal: who.principal.clone(), context: who.context, privileged_mounts: mounts };
        let p = self.deploy.prepare_current(&u.app, &ImageChange::Keep, &who.principal).await?;
        let d = self.deploy.start(p, DeploymentKind::Apply, &starter, &self.jobs).await?;

        if let Some(id) = d.job_id {
            jobs.push(self.deploy.job(id).await?);
        }

        Ok(())
    }
}
