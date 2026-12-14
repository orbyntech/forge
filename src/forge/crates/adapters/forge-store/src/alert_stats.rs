//! Alarm statistics (`forge_core::alert_stats`): counts over the alarms and
//! notification deliveries of one workspace.

use async_trait::async_trait;
use forge_core::alert_stats::{AlarmCounts, AlarmStatsQuery, BucketCount, DeliveryCounts, RuleCount};
use forge_core::time_buckets::TimeWindow;
use forge_core::{DomainResult, WorkspaceId};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn bucket_rows(rows: &[AnyRow]) -> DomainResult<Vec<BucketCount>> {
    rows.iter().map(|r| Ok(BucketCount { bucket: int(r, "bucket")?, count: int(r, "n")? })).collect()
}

impl Store {
    /// Alarms per bucket of `time_col` (`fired_at` or `resolved_at`) at or
    /// after the window's start.
    async fn alarm_buckets(&self, ws: &str, w: &TimeWindow, time_col: &str) -> DomainResult<Vec<BucketCount>> {
        // `time_col` is one of two fixed column names, never input.
        let sql = format!(
            "SELECT ({time_col} - $2) / $3 AS bucket, COUNT(*) AS n FROM alarms
             WHERE workspace_id = $1 AND {time_col} IS NOT NULL AND {time_col} >= $2
             GROUP BY 1 ORDER BY 1"
        );
        let rows = sqlx::query(&sql)
            .bind(ws.to_owned())
            .bind(w.from.0)
            .bind(w.step_ms.max(1))
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;

        bucket_rows(&rows)
    }
}

#[async_trait]
impl AlarmStatsQuery for Store {
    async fn alarm_counts(&self, workspace: WorkspaceId, w: &TimeWindow, rules: u32) -> DomainResult<AlarmCounts> {
        let ws = workspace.to_string();
        let fired = self.alarm_buckets(&ws, w, "fired_at").await?;
        let resolved = self.alarm_buckets(&ws, w, "resolved_at").await?;

        let rule_rows = sqlx::query(
            "SELECT rule_id, MAX(title) AS title, COUNT(*) AS n FROM alarms
             WHERE workspace_id = $1 AND fired_at >= $2
             GROUP BY rule_id ORDER BY n DESC, rule_id LIMIT $3",
        )
        .bind(ws.clone())
        .bind(w.from.0)
        .bind(i64::from(rules.clamp(1, 100)))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;
        let per_rule = rule_rows
            .iter()
            .map(|r| Ok(RuleCount { rule_id: parsed(r, "rule_id")?, title: text(r, "title")?, fired: int(r, "n")? }))
            .collect::<DomainResult<Vec<_>>>()?;

        // SUM of BIGINT is NUMERIC on Postgres: cast it back.
        let mttr = sqlx::query(
            "SELECT COUNT(*) AS n, COALESCE(CAST(SUM(resolved_at - fired_at) AS BIGINT), 0) AS total FROM alarms
             WHERE workspace_id = $1 AND fired_at >= $2 AND state = 'resolved' AND resolved_at IS NOT NULL",
        )
        .bind(ws.clone())
        .bind(w.from.0)
        .fetch_one(self.pool())
        .await
        .map_err(db_err)?;

        let delivery_rows = sqlx::query(
            "SELECT status, COUNT(*) AS n FROM notification_deliveries
             WHERE workspace_id = $1 AND created_at >= $2 GROUP BY status",
        )
        .bind(ws)
        .bind(w.from.0)
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;
        let mut deliveries = DeliveryCounts::default();

        for r in &delivery_rows {
            let n = int(r, "n")?;

            match text(r, "status")?.as_str() {
                "sent" => deliveries.sent += n,
                "failed" => deliveries.failed += n,
                "pending" | "sending" => deliveries.pending += n,
                _ => {}
            }
        }

        Ok(AlarmCounts {
            fired,
            resolved,
            per_rule,
            resolved_alarms: int(&mttr, "n")?,
            resolve_ms_total: int(&mttr, "total")?,
            deliveries,
        })
    }
}
