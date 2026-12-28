//! Which environments a node belongs to.

use async_trait::async_trait;
use forge_core::model::{ClusterMode, Environment};
use forge_core::node_environments::NodeEnvironments;
use forge_core::{DomainResult, ServerId};

use crate::tenancy::env_row;
use crate::{Store, db_err};

#[async_trait]
impl NodeEnvironments for Store {
    async fn environments_on(&self, server: ServerId) -> DomainResult<Vec<Environment>> {
        let rows = sqlx::query(
            "SELECT * FROM environments WHERE id IN (
                 SELECT n.environment_id FROM servers n WHERE n.id = $1 AND n.environment_id IS NOT NULL
                 UNION
                 SELECT a.environment_id FROM services a JOIN service_instances i ON i.service_id = a.id
                 WHERE i.server_id = $1
                 UNION
                 SELECT s.environment_id FROM stacks s JOIN stack_nodes p ON p.stack_id = s.id
                 WHERE p.server_id = $1
                 UNION
                 SELECT e.id FROM environments e
                 JOIN clusters c ON c.id = e.cluster_id
                 JOIN servers n ON n.cluster_id = c.id
                 WHERE n.id = $1 AND c.mode = $2
                   AND (EXISTS (SELECT 1 FROM services a WHERE a.environment_id = e.id)
                        OR EXISTS (SELECT 1 FROM stacks s WHERE s.environment_id = e.id))
             ) ORDER BY name, id",
        )
        .bind(server.to_string())
        .bind(ClusterMode::Swarm.as_str())
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(env_row).collect()
    }
}
