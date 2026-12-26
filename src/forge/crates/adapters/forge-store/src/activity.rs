//! The events of the console's Live events panel (D-324).

use async_trait::async_trait;
use forge_core::activity::{Activity, ActivityRepository, MAX_PAGE};
use forge_core::notifications::AlarmTransition;
use forge_core::{DomainError, DomainResult, JobId, Timestamp};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn activity_row(r: &AnyRow) -> DomainResult<Activity> {
    let mut a: Activity = serde_json::from_value(json(r, "body")?).map_err(DomainError::internal)?;
    a.visible_to = serde_json::from_value(json(r, "visible_to")?).map_err(DomainError::internal)?;

    Ok(a)
}

impl Store {
    async fn write_activity(&self, a: &Activity, on_conflict: &str) -> DomainResult<u64> {
        let done = sqlx::query(&format!(
            "INSERT INTO activity (id, at, background, unfinished, body, visible_to) VALUES ($1, $2, $3, $4, $5, $6)
             ON CONFLICT (id) DO {on_conflict}"
        ))
        .bind(&a.id)
        .bind(a.at.0)
        .bind(b(a.background))
        .bind(a.unfinished_job().map(|j| j.to_string()))
        .bind(serde_json::to_string(a).map_err(DomainError::internal)?)
        .bind(serde_json::to_string(&a.visible_to).map_err(DomainError::internal)?)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected())
    }
}

#[async_trait]
impl ActivityRepository for Store {
    async fn put_activity(&self, a: &Activity) -> DomainResult<()> {
        let update = "UPDATE SET at = $2, background = $3, unfinished = $4, body = $5, visible_to = $6";
        self.write_activity(a, update).await?;

        Ok(())
    }

    async fn add_activity(&self, a: &Activity) -> DomainResult<bool> {
        Ok(self.write_activity(a, "NOTHING").await? > 0)
    }

    async fn get_activity(&self, id: &str) -> DomainResult<Option<Activity>> {
        let r = sqlx::query("SELECT body, visible_to FROM activity WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        r.as_ref().map(activity_row).transpose()
    }

    async fn recent_activity(
        &self,
        before: Option<Timestamp>,
        background: bool,
        limit: u32,
    ) -> DomainResult<Vec<Activity>> {
        let rows = sqlx::query(&format!(
            "SELECT body, visible_to FROM activity WHERE background <= $1 AND at < $2 ORDER BY at DESC, id DESC LIMIT {}",
            limit.clamp(1, MAX_PAGE)
        ))
        .bind(b(background))
        .bind(before.map_or(i64::MAX, |t| t.0))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(activity_row).collect()
    }

    async fn unfinished_activity(&self, limit: u32) -> DomainResult<Vec<JobId>> {
        let rows = sqlx::query(&format!(
            "SELECT unfinished FROM activity WHERE unfinished IS NOT NULL ORDER BY at DESC LIMIT {}",
            limit.clamp(1, 1000)
        ))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(|r| parsed(r, "unfinished")).collect()
    }

    async fn sweep_activity(&self, before: Timestamp, background_before: Timestamp) -> DomainResult<u64> {
        let done = sqlx::query("DELETE FROM activity WHERE at < $1 OR (background = 1 AND at < $2)")
            .bind(before.0)
            .bind(background_before.0)
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(done.rows_affected())
    }

    async fn alarm_changes(&self, after: Timestamp, limit: u32) -> DomainResult<Vec<AlarmTransition>> {
        let rows = sqlx::query(&format!(
            "SELECT alarm_id, kind, workspace_id, at FROM alarm_transitions WHERE at > $1
             ORDER BY at, alarm_id LIMIT {}",
            limit.clamp(1, 1000)
        ))
        .bind(after.0)
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(crate::notifications::transition_row).collect()
    }
}
