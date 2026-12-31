//! The newest release rollout of each service, for alert rules (D-360).

use async_trait::async_trait;
use forge_core::DomainResult;
use forge_core::alerts::{NewestRollout, NewestRollouts};
use forge_core::deploy::DeploymentState;

use crate::row::*;
use crate::{Store, db_err};

/// Rollouts of services that still exist, without the rollbacks Forge
/// started by itself. `replaced` is 1 when a deploy in place came after.
const NEWEST: &str = "SELECT d.service_id AS service_id, d.state AS state, d.created_at AS created_at,
        d.finished_at AS finished_at,
        CAST(CASE WHEN EXISTS (SELECT 1 FROM deploy_runs r
                               WHERE r.service_id = d.service_id AND r.created_at > d.created_at)
             THEN 1 ELSE 0 END AS BIGINT) AS replaced
     FROM services s JOIN deployments d ON d.id = (
        SELECT n.id FROM deployments n WHERE n.service_id = s.id AND n.kind <> 'auto_rollback'
        ORDER BY n.created_at DESC, n.id DESC LIMIT 1)";

#[async_trait]
impl NewestRollouts for Store {
    async fn newest_rollouts(&self) -> DomainResult<Vec<NewestRollout>> {
        let rows = sqlx::query(NEWEST).fetch_all(self.pool()).await.map_err(db_err)?;

        rows.iter()
            .map(|r| {
                Ok(NewestRollout {
                    service: parsed(r, "service_id")?,
                    state: enum_col(r, "state", DeploymentState::parse)?,
                    started_at: ts(r, "created_at")?,
                    finished_at: opt_ts(r, "finished_at")?,
                    replaced: int(r, "replaced")? != 0,
                })
            })
            .collect()
    }
}
