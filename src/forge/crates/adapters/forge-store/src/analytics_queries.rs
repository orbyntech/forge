//! Saved SQL queries on the analytics store.

use async_trait::async_trait;
use forge_core::analytics_sql::{AnalyticsQuery, AnalyticsQueryRepository, MAX_QUERIES, QueryCreated};
use forge_core::*;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn limit(max: usize) -> i64 {
    i64::try_from(max).unwrap_or(i64::MAX)
}

fn query(r: &AnyRow) -> DomainResult<AnalyticsQuery> {
    Ok(AnalyticsQuery {
        id: parsed(r, "id")?,
        name: text(r, "name")?,
        sql: text(r, "query")?,
        created_at: ts(r, "created_at")?,
        updated_at: ts(r, "updated_at")?,
    })
}

#[async_trait]
impl AnalyticsQueryRepository for Store {
    async fn list_queries(&self) -> DomainResult<Vec<AnalyticsQuery>> {
        let rows =
            sqlx::query("SELECT id, name, query, created_at, updated_at FROM analytics_queries ORDER BY name LIMIT $1")
                .bind(limit(MAX_QUERIES))
                .fetch_all(self.pool())
                .await
                .map_err(db_err)?;

        rows.iter().map(query).collect()
    }

    async fn get_query(&self, id: AnalyticsQueryId) -> DomainResult<Option<AnalyticsQuery>> {
        let row = sqlx::query("SELECT id, name, query, created_at, updated_at FROM analytics_queries WHERE id = $1")
            .bind(id.to_string())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        row.as_ref().map(query).transpose()
    }

    async fn create_query(&self, q: &AnalyticsQuery, max: usize) -> DomainResult<QueryCreated> {
        // One statement: the count and the insert see the same snapshot; a
        // taken name is skipped by the unique index.
        let done = sqlx::query(
            "INSERT INTO analytics_queries (id, name, query, created_at, updated_at) \
             SELECT $1, $2, $3, $4, $4 FROM (SELECT COUNT(*) AS n FROM analytics_queries) c WHERE c.n < $5 \
             ON CONFLICT (name) DO NOTHING",
        )
        .bind(q.id.to_string())
        .bind(&q.name)
        .bind(&q.sql)
        .bind(q.created_at.0)
        .bind(limit(max))
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        if done.rows_affected() > 0 {
            return Ok(QueryCreated::Created);
        }

        let taken = sqlx::query("SELECT 1 AS one FROM analytics_queries WHERE name = $1")
            .bind(&q.name)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        Ok(if taken.is_some() { QueryCreated::NameTaken } else { QueryCreated::Full })
    }

    async fn update_query(&self, q: &AnalyticsQuery) -> DomainResult<bool> {
        let done = sqlx::query("UPDATE analytics_queries SET name = $1, query = $2, updated_at = $3 WHERE id = $4")
            .bind(&q.name)
            .bind(&q.sql)
            .bind(q.updated_at.0)
            .bind(q.id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }

    async fn delete_query(&self, id: AnalyticsQueryId) -> DomainResult<bool> {
        let done = sqlx::query("DELETE FROM analytics_queries WHERE id = $1")
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }
}
