//! Per-user log signals (saved log filters).

use async_trait::async_trait;
use forge_core::log_signals::{LogSignal, LogSignalFilter, LogSignalRepository, MAX_SIGNALS, SignalCreated};
use forge_core::*;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn limit(max: usize) -> i64 {
    i64::try_from(max).unwrap_or(i64::MAX)
}

fn encode(f: &LogSignalFilter) -> DomainResult<String> {
    serde_json::to_string(f).map_err(DomainError::internal)
}

fn signal(r: &AnyRow) -> DomainResult<LogSignal> {
    let filter: LogSignalFilter = serde_json::from_str(&text(r, "filter")?).map_err(DomainError::internal)?;

    Ok(LogSignal {
        id: parsed(r, "id")?,
        user_id: parsed(r, "user_id")?,
        name: text(r, "name")?,
        filter,
        created_at: ts(r, "created_at")?,
        updated_at: ts(r, "updated_at")?,
    })
}

#[async_trait]
impl LogSignalRepository for Store {
    async fn list_signals(&self, user: UserId) -> DomainResult<Vec<LogSignal>> {
        let rows = sqlx::query(
            "SELECT id, user_id, name, filter, created_at, updated_at FROM log_signals WHERE user_id = $1 \
             ORDER BY name LIMIT $2",
        )
        .bind(user.to_string())
        .bind(limit(MAX_SIGNALS))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(signal).collect()
    }

    async fn create_signal(&self, s: &LogSignal, max: usize) -> DomainResult<SignalCreated> {
        // One statement: the count and the insert see the same snapshot, so
        // concurrent creates can't pass the cap together; a taken name is
        // skipped by the unique index.
        let done = sqlx::query(
            "INSERT INTO log_signals (id, user_id, name, filter, created_at, updated_at) \
             SELECT $1, $2, $3, $4, $5, $5 FROM (SELECT COUNT(*) AS n FROM log_signals WHERE user_id = $2) c \
             WHERE c.n < $6 \
             ON CONFLICT (user_id, name) DO NOTHING",
        )
        .bind(s.id.to_string())
        .bind(s.user_id.to_string())
        .bind(&s.name)
        .bind(encode(&s.filter)?)
        .bind(s.created_at.0)
        .bind(limit(max))
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        if done.rows_affected() > 0 {
            return Ok(SignalCreated::Created);
        }

        let taken = sqlx::query("SELECT 1 AS one FROM log_signals WHERE user_id = $1 AND name = $2")
            .bind(s.user_id.to_string())
            .bind(&s.name)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        Ok(if taken.is_some() { SignalCreated::NameTaken } else { SignalCreated::Full })
    }

    async fn update_signal(&self, s: &LogSignal) -> DomainResult<bool> {
        let done = sqlx::query(
            "UPDATE log_signals SET name = $1, filter = $2, updated_at = $3 WHERE id = $4 AND user_id = $5",
        )
        .bind(&s.name)
        .bind(encode(&s.filter)?)
        .bind(s.updated_at.0)
        .bind(s.id.to_string())
        .bind(s.user_id.to_string())
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }

    async fn delete_signal(&self, user: UserId, id: LogSignalId) -> DomainResult<bool> {
        let done = sqlx::query("DELETE FROM log_signals WHERE id = $1 AND user_id = $2")
            .bind(id.to_string())
            .bind(user.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }
}
