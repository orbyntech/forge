//! Which environments a node belongs to.

use async_trait::async_trait;
use forge_core::model::{ClusterMode, Environment};
use forge_core::node_environments::NodeEnvironments;
use forge_core::{DomainResult, ServerId};

use crate::row::parsed;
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

    async fn protected_nodes(&self) -> DomainResult<Vec<ServerId>> {
        let rows = sqlx::query(
            "SELECT n.id FROM servers n JOIN environments e ON e.id = n.environment_id WHERE e.protected = 1
             UNION
             SELECT i.server_id AS id FROM service_instances i JOIN services a ON a.id = i.service_id
             JOIN environments e ON e.id = a.environment_id WHERE e.protected = 1
             UNION
             SELECT p.server_id AS id FROM stack_nodes p JOIN stacks s ON s.id = p.stack_id
             JOIN environments e ON e.id = s.environment_id WHERE e.protected = 1
             UNION
             SELECT n.id FROM servers n JOIN clusters c ON c.id = n.cluster_id
             JOIN environments e ON e.cluster_id = c.id
             WHERE c.mode = $1 AND e.protected = 1
               AND (EXISTS (SELECT 1 FROM services a WHERE a.environment_id = e.id)
                    OR EXISTS (SELECT 1 FROM stacks s WHERE s.environment_id = e.id))",
        )
        .bind(ClusterMode::Swarm.as_str())
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(|r| parsed(r, "id")).collect()
    }
}
