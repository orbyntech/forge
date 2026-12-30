//! The alert evaluator's state: trackers and cursors (#11, D-087).

use async_trait::async_trait;
use forge_core::alerts::AlertStateRepository;
use forge_core::*;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn tracker_row(r: &AnyRow) -> DomainResult<(String, i64, serde_json::Value)> {
    Ok((text(r, "fingerprint")?, int(r, "rule_revision")?, json(r, "state")?))
}

#[async_trait]
impl AlertStateRepository for Store {
    async fn trackers(&self) -> DomainResult<Vec<(String, i64, serde_json::Value)>> {
        let rows = sqlx::query("SELECT fingerprint, rule_revision, state FROM alert_trackers")
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;
        rows.iter().map(tracker_row).collect()
    }

    async fn trackers_of(&self, fingerprints: &[String]) -> DomainResult<Vec<(String, i64, serde_json::Value)>> {
        let mut out = Vec::with_capacity(fingerprints.len());

        for chunk in fingerprints.chunks(200) {
            let marks: Vec<String> = (1..=chunk.len()).map(|i| format!("${i}")).collect();
            let sql = format!(
                "SELECT fingerprint, rule_revision, state FROM alert_trackers WHERE fingerprint IN ({})",
                marks.join(", ")
            );
            let mut q = sqlx::query(&sql);

            for fp in chunk {
                q = q.bind(fp.clone());
            }

            for r in q.fetch_all(self.pool()).await.map_err(db_err)? {
                out.push(tracker_row(&r)?);
            }
        }

        Ok(out)
    }

    async fn save_trackers(
        &self,
        rows: &[(String, AlertRuleId, i64, serde_json::Value)],
        at: Timestamp,
    ) -> DomainResult<()> {
        let mut tx = self.pool().begin().await.map_err(db_err)?;

        for (fp, rule, rev, state) in rows {
            sqlx::query(
                "INSERT INTO alert_trackers (fingerprint, rule_id, rule_revision, state, updated_at) VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT (fingerprint) DO UPDATE SET rule_id = $2, rule_revision = $3, state = $4, updated_at = $5",
            )
            .bind(fp.clone())
            .bind(rule.to_string())
            .bind(*rev)
            .bind(state.to_string())
            .bind(at.0)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)?;

        Ok(())
    }

    async fn delete_trackers(&self, fingerprints: &[String]) -> DomainResult<()> {
        for fp in fingerprints {
            sqlx::query("DELETE FROM alert_trackers WHERE fingerprint = $1")
                .bind(fp.clone())
                .execute(self.pool())
                .await
                .map_err(db_err)?;
        }

        Ok(())
    }

    async fn cursor(&self, name: &str) -> DomainResult<i64> {
        let r = sqlx::query("SELECT seq FROM alert_cursors WHERE name = $1")
            .bind(name.to_owned())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map_or(Ok(0), |r| int(r, "seq"))
    }

    async fn set_cursor(&self, name: &str, seq: i64) -> DomainResult<()> {
        sqlx::query("INSERT INTO alert_cursors (name, seq) VALUES ($1, $2) ON CONFLICT (name) DO UPDATE SET seq = $2")
            .bind(name.to_owned())
            .bind(seq)
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }
}
