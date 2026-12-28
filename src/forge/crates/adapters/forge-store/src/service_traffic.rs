//! The switch for unhealthy copies and the copies that are held (D-330).

use async_trait::async_trait;
use forge_core::service_traffic::{HeldCopy, ServiceTraffic, ServiceTrafficRepository};
use forge_core::{DomainResult, ServiceId};

use crate::row::*;
use crate::{Store, db_err};

#[async_trait]
impl ServiceTrafficRepository for Store {
    async fn watched_services(&self) -> DomainResult<Vec<ServiceId>> {
        let rows = sqlx::query(
            "SELECT t.service_id FROM service_traffic t
             WHERE t.take_out_unhealthy = 1 OR t.apply_pending = 1
                OR EXISTS (SELECT 1 FROM service_traffic_holds h WHERE h.service_id = t.service_id)
             ORDER BY t.service_id",
        )
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(|r| parsed(r, "service_id")).collect()
    }

    async fn service_traffic(&self, service: ServiceId) -> DomainResult<ServiceTraffic> {
        let row = sqlx::query("SELECT take_out_unhealthy, apply_pending FROM service_traffic WHERE service_id = $1")
            .bind(service.to_string())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        let Some(row) = row else { return Ok(ServiceTraffic::default()) };
        let held =
            sqlx::query("SELECT server_id, since FROM service_traffic_holds WHERE service_id = $1 ORDER BY server_id")
                .bind(service.to_string())
                .fetch_all(self.pool())
                .await
                .map_err(db_err)?;

        Ok(ServiceTraffic {
            take_out_unhealthy: flag(&row, "take_out_unhealthy")?,
            apply_pending: flag(&row, "apply_pending")?,
            held: held
                .iter()
                .map(|r| Ok(HeldCopy { server_id: parsed(r, "server_id")?, since: ts(r, "since")? }))
                .collect::<DomainResult<_>>()?,
        })
    }

    async fn set_take_out_unhealthy(&self, service: ServiceId, on: bool) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO service_traffic (service_id, take_out_unhealthy, apply_pending) VALUES ($1, $2, 0)
             ON CONFLICT (service_id) DO UPDATE SET take_out_unhealthy = $2",
        )
        .bind(service.to_string())
        .bind(i64::from(on))
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn put_held_copies(&self, service: ServiceId, held: &[HeldCopy]) -> DomainResult<()> {
        let mut tx = self.pool().begin().await.map_err(db_err)?;
        sqlx::query(
            "INSERT INTO service_traffic (service_id, take_out_unhealthy, apply_pending) VALUES ($1, 0, 1)
             ON CONFLICT (service_id) DO UPDATE SET apply_pending = 1",
        )
        .bind(service.to_string())
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        sqlx::query("DELETE FROM service_traffic_holds WHERE service_id = $1")
            .bind(service.to_string())
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;

        for h in held {
            sqlx::query("INSERT INTO service_traffic_holds (service_id, server_id, since) VALUES ($1, $2, $3)")
                .bind(service.to_string())
                .bind(h.server_id.to_string())
                .bind(h.since.0)
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)
    }

    async fn endpoints_applied(&self, service: ServiceId) -> DomainResult<()> {
        sqlx::query("UPDATE service_traffic SET apply_pending = 0 WHERE service_id = $1")
            .bind(service.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(())
    }
}
