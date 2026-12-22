//! Approvals of changes AI connectors asked for (migration 0014).

use async_trait::async_trait;
use forge_core::model::{Approval, ApprovalStatus};
use forge_core::ports::{ApprovalRepository, ApprovalSweep, Queued};
use forge_core::*;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn approval_row(r: &AnyRow) -> DomainResult<Approval> {
    let json = |col: &str| -> DomainResult<Option<serde_json::Value>> {
        opt_text(r, col)?.map(|t| serde_json::from_str(&t).map_err(DomainError::internal)).transpose()
    };
    Ok(Approval {
        id: text(r, "id")?,
        kind: text(r, "kind")?,
        user_id: parsed(r, "user_id")?,
        connection_id: opt_text(r, "connection_id")?,
        requester: text(r, "requester")?,
        action: text(r, "action")?,
        request: json("request")?.unwrap_or(serde_json::Value::Null),
        summary: text(r, "summary")?,
        mfa_required: flag(r, "mfa_required")?,
        status: ApprovalStatus::from_name(&text(r, "status")?),
        created_at: ts(r, "created_at")?,
        expires_at: ts(r, "expires_at")?,
        decided_by: opt_text(r, "decided_by")?.and_then(|s| s.parse().ok()),
        decided_at: opt_ts(r, "decided_at")?,
        result: json("result")?,
        error: opt_text(r, "error")?,
        operation_key: opt_text(r, "operation_key")?,
    })
}

/// Writes one approval row with any executor (pool or transaction).
async fn insert<'e, E>(e: E, a: &Approval) -> DomainResult<()>
where
    E: sqlx::Executor<'e, Database = sqlx::Any>,
{
    sqlx::query(
        "INSERT INTO approvals (id, kind, user_id, connection_id, requester, action, request, summary, mfa_required,
                                status, created_at, expires_at, decided_by, decided_at, result, error, operation_key)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
    )
    .bind(&a.id)
    .bind(&a.kind)
    .bind(a.user_id.to_string())
    .bind(a.connection_id.clone())
    .bind(&a.requester)
    .bind(&a.action)
    .bind(a.request.to_string())
    .bind(&a.summary)
    .bind(b(a.mfa_required))
    .bind(a.status.as_str())
    .bind(a.created_at.0)
    .bind(a.expires_at.0)
    .bind(a.decided_by.map(|u| u.to_string()))
    .bind(a.decided_at.map(|t| t.0))
    .bind(a.result.as_ref().map(ToString::to_string))
    .bind(a.error.clone())
    .bind(a.operation_key.clone())
    .execute(e)
    .await
    .map_err(db_err)?;

    Ok(())
}

#[async_trait]
impl ApprovalRepository for Store {
    async fn create_approval(&self, a: &Approval) -> DomainResult<()> {
        insert(self.pool(), a).await
    }

    async fn create_approval_capped(&self, a: &Approval, cap: u64) -> DomainResult<Queued> {
        let Some(conn) = a.connection_id.as_deref() else {
            return Err(DomainError::Invalid("a capped approval needs a connection".into()));
        };

        let mut tx = self.pool().begin().await.map_err(db_err)?;

        // Writing the connection row first serialises racing inserts for it:
        // PostgreSQL holds the row lock and SQLite the write lock until commit.
        // A revoked connection matches no row, so a revoke that commits first
        // stops the insert; one that commits later finds the approval and
        // cancels it with the connection's others.
        let locked = sqlx::query(
            "UPDATE agent_connections SET last_used_at = last_used_at WHERE id = $1 AND revoked_at IS NULL",
        )
            .bind(conn)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;

        if locked.rows_affected() != 1 {
            return Ok(Queued::Full);
        }

        // Under the same lock, so two calls with one key cannot both insert.
        if let Some(key) = &a.operation_key {
            let r = sqlx::query("SELECT * FROM approvals WHERE connection_id = $1 AND operation_key = $2")
                .bind(conn)
                .bind(key)
                .fetch_optional(&mut *tx)
                .await
                .map_err(db_err)?;

            if let Some(r) = r {
                return Ok(Queued::Existing(Box::new(approval_row(&r)?)));
            }
        }

        let r = sqlx::query(
            "SELECT COUNT(*) AS n FROM approvals WHERE connection_id = $1 AND status = 'pending' AND expires_at > $2",
        )
        .bind(conn)
        .bind(a.created_at.0)
        .fetch_one(&mut *tx)
        .await
        .map_err(db_err)?;

        // A count that does not fit is over every cap.
        if u64::try_from(int(&r, "n")?).unwrap_or(u64::MAX) >= cap {
            return Ok(Queued::Full);
        }

        insert(&mut *tx, a).await?;
        tx.commit().await.map_err(db_err)?;

        Ok(Queued::Created)
    }

    async fn get_approval(&self, id: &str) -> DomainResult<Option<Approval>> {
        let r = sqlx::query("SELECT * FROM approvals WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(approval_row).transpose()
    }

    async fn list_approvals(
        &self,
        user: Option<UserId>,
        status: Option<ApprovalStatus>,
        limit: u32,
    ) -> DomainResult<Vec<Approval>> {
        // Expiry is derived from `expires_at`, so an expired one is stored as pending.
        let stored = status.map(|s| match s {
            ApprovalStatus::Expired => ApprovalStatus::Pending,
            other => other,
        });

        let mut sql = String::from("SELECT * FROM approvals WHERE 1 = 1");
        let mut n = 0;

        if user.is_some() {
            n += 1;
            sql.push_str(&format!(" AND user_id = ${n}"));
        }

        if stored.is_some() {
            n += 1;
            sql.push_str(&format!(" AND status = ${n}"));
        }

        n += 1;
        sql.push_str(&format!(
            " ORDER BY CASE WHEN status = 'pending' THEN 0 ELSE 1 END, created_at DESC LIMIT ${n}"
        ));

        let mut q = sqlx::query(&sql);

        if let Some(u) = user {
            q = q.bind(u.to_string());
        }

        if let Some(s) = &stored {
            q = q.bind(s.as_str().to_owned());
        }

        let rows = q.bind(i64::from(limit)).fetch_all(self.pool()).await.map_err(db_err)?;

        rows.iter().map(approval_row).collect()
    }

    async fn count_pending(&self, connection_id: &str) -> DomainResult<u64> {
        let r = sqlx::query("SELECT COUNT(*) AS n FROM approvals WHERE connection_id = $1 AND status = 'pending'")
            .bind(connection_id)
            .fetch_one(self.pool())
            .await
            .map_err(db_err)?;
        Ok(u64::try_from(int(&r, "n")?).unwrap_or(0))
    }

    async fn decide_approval(&self, id: &str, status: ApprovalStatus, by: UserId, at: Timestamp) -> DomainResult<bool> {
        let res = sqlx::query(
            "UPDATE approvals SET status = $1, decided_by = $2, decided_at = $3
             WHERE id = $4 AND status = 'pending' AND expires_at > $3",
        )
        .bind(status.as_str())
        .bind(by.to_string())
        .bind(at.0)
        .bind(id)
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(res.rows_affected() == 1)
    }

    async fn finish_approval(
        &self,
        id: &str,
        status: ApprovalStatus,
        result: Option<&serde_json::Value>,
        error: Option<&str>,
    ) -> DomainResult<()> {
        // A run that outlived the sweep's patience still records its outcome.
        sqlx::query(
            "UPDATE approvals SET status = $1, result = $2, error = $3
             WHERE id = $4 AND status IN ('approved', 'unknown')",
        )
        .bind(status.as_str())
        .bind(result.map(ToString::to_string))
        .bind(error)
        .bind(id)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn sweep_approvals(&self, sweep: ApprovalSweep) -> DomainResult<u64> {
        let expired =
            sqlx::query("UPDATE approvals SET status = 'expired' WHERE status = 'pending' AND expires_at <= $1")
                .bind(sweep.now.0)
                .execute(self.pool())
                .await
                .map_err(db_err)?;

        // Claimed but never finished: Forge stopped mid-run. Never replayed.
        let unknown = sqlx::query(
            "UPDATE approvals SET status = 'unknown',
                    error = 'Forge stopped before it recorded the outcome: check the target before asking again'
             WHERE status = 'approved' AND decided_at < $1",
        )
        .bind(sweep.stale_before.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        let dropped =
            sqlx::query("DELETE FROM approvals WHERE status <> 'pending' AND status <> 'approved' AND created_at < $1")
                .bind(sweep.drop_before.0)
                .execute(self.pool())
                .await
                .map_err(db_err)?;

        Ok(expired.rows_affected() + unknown.rows_affected() + dropped.rows_affected())
    }

    async fn cancel_pending_approvals(
        &self,
        connection_id: &str,
        by: UserId,
        at: Timestamp,
    ) -> DomainResult<Vec<String>> {
        let rows = sqlx::query("SELECT id FROM approvals WHERE connection_id = $1 AND status = 'pending'")
            .bind(connection_id)
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;
        let mut cancelled = Vec::new();

        for r in &rows {
            let id = text(r, "id")?;

            // Same guard as deciding: one that was approved meanwhile is left alone.
            let res = sqlx::query(
                "UPDATE approvals SET status = 'cancelled', decided_by = $1, decided_at = $2
                 WHERE id = $3 AND status = 'pending'",
            )
            .bind(by.to_string())
            .bind(at.0)
            .bind(&id)
            .execute(self.pool())
            .await
            .map_err(db_err)?;

            if res.rows_affected() == 1 {
                cancelled.push(id);
            }
        }

        Ok(cancelled)
    }
}
