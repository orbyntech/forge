//! What the database holds and its housekeeping (`forge_core::datastore`,
//! D-358).

use async_trait::async_trait;
use forge_core::datastore::{
    DEPLOYMENTS_KEPT, DataStore, PRIVILEGED_APPROVAL_PREFIX, StoreEngine, StoreFacts, StoreHistory, StoreTable,
};
use forge_core::{DomainError, DomainResult, Timestamp};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

/// Finished jobs from before `$1` that nothing refers to. Forge looks up the
/// account behind the last job of a service, stack or package, so those stay
/// however old they are; so does the job a privileged approval rests on.
fn old_jobs() -> String {
    format!(
        "SELECT j.id FROM jobs j
     WHERE j.status IN ('succeeded', 'failed', 'cancelled') AND j.updated_at < $1
       AND NOT EXISTS (SELECT 1 FROM service_instances x WHERE x.last_job_id = j.id)
       AND NOT EXISTS (SELECT 1 FROM installations x WHERE x.last_job_id = j.id)
       AND NOT EXISTS (SELECT 1 FROM stack_nodes x WHERE x.last_job_id = j.id)
       AND NOT EXISTS (SELECT 1 FROM deployments x WHERE x.job_id = j.id)
       AND NOT EXISTS (SELECT 1 FROM settings x WHERE x.key LIKE '{PRIVILEGED_APPROVAL_PREFIX}%' AND x.value LIKE '%' || j.id || '%')"
    )
}

/// Finished deployments from before `$1`, without the newest ones and the
/// last successful one of each service: that one is its current release.
fn old_deployments() -> String {
    format!(
        "SELECT d.id FROM (
             SELECT id, finished_at,
                    ROW_NUMBER() OVER (PARTITION BY service_id ORDER BY created_at DESC, id DESC) AS place,
                    ROW_NUMBER() OVER (PARTITION BY service_id, state ORDER BY finished_at DESC, created_at DESC)
                        AS place_in_state,
                    state
             FROM deployments
         ) d
         WHERE d.finished_at IS NOT NULL AND d.finished_at < $1 AND d.place > {DEPLOYMENTS_KEPT}
           AND NOT (d.state = 'succeeded' AND d.place_in_state = 1)
           AND NOT EXISTS (SELECT 1 FROM deployment_locks l WHERE l.deployment_id = d.id)"
    )
}

/// Alarms over since before `$1`, with no message left to plan or send.
const OLD_ALARMS: &str = "SELECT a.id FROM alarms a
     WHERE a.state <> 'firing' AND a.resolved_at IS NOT NULL AND a.resolved_at < $1
       AND NOT EXISTS (SELECT 1 FROM alarm_transitions t WHERE t.alarm_id = a.id AND t.planned_at IS NULL)
       AND NOT EXISTS (SELECT 1 FROM notification_deliveries n
                       WHERE n.alarm_id = a.id
                         AND (n.status NOT IN ('sent', 'failed', 'cancelled', 'suppressed')
                              OR (n.status = 'suppressed' AND n.released_at IS NULL)))";

/// Settled messages from before `$1`, as `prune_deliveries` picks them.
const OLD_DELIVERIES: &str = "SELECT id FROM notification_deliveries
     WHERE created_at < $1
       AND (status IN ('sent', 'failed', 'cancelled') OR (status = 'suppressed' AND released_at IS NOT NULL))";

const OLD_ACTIVITY: &str = "SELECT id FROM activity WHERE at < $1";

/// How one kind of history is found and deleted: the ids to delete, and the
/// statements that take them (`{ids}`), what belongs to an entry first.
struct Clearing {
    old: String,
    deletes: &'static [&'static str],
}

/// `None` for the health history, whose rows have no id.
fn clearing(what: StoreHistory) -> Option<Clearing> {
    let (old, deletes): (String, &[&str]) = match what {
        StoreHistory::Jobs => (
            old_jobs(),
            &[
                "DELETE FROM job_steps WHERE job_id IN ({ids})",
                "DELETE FROM deploy_run_jobs WHERE job_id IN ({ids})",
                "DELETE FROM jobs WHERE id IN ({ids})",
            ],
        ),
        StoreHistory::Deployments => (
            old_deployments(),
            &[
                "DELETE FROM deployment_events WHERE deployment_id IN ({ids})",
                "DELETE FROM deployments WHERE id IN ({ids})",
            ],
        ),
        StoreHistory::Alarms => (
            OLD_ALARMS.to_owned(),
            &[
                "DELETE FROM alarm_events WHERE alarm_id IN ({ids})",
                "DELETE FROM alarm_transitions WHERE alarm_id IN ({ids})",
                "DELETE FROM alarms WHERE id IN ({ids})",
            ],
        ),
        StoreHistory::Notifications => (
            OLD_DELIVERIES.to_owned(),
            &[
                "DELETE FROM notification_attempts WHERE delivery_id IN ({ids})",
                "DELETE FROM notification_deliveries WHERE id IN ({ids})",
            ],
        ),
        StoreHistory::Activity => (OLD_ACTIVITY.to_owned(), &["DELETE FROM activity WHERE id IN ({ids})"]),
        StoreHistory::HealthHistory => return None,
    };

    Some(Clearing { old, deletes })
}

/// A size or count of the engine; it is never negative.
fn size(r: &AnyRow, col: &str) -> DomainResult<u64> {
    Ok(u64::try_from(int(r, col)?).unwrap_or(0))
}

fn table(r: &AnyRow) -> DomainResult<StoreTable> {
    Ok(StoreTable { name: text(r, "name")?, rows: size(r, "n")?, bytes: size(r, "bytes")? })
}

impl Store {
    async fn number(&self, sql: &str) -> DomainResult<u64> {
        size(&sqlx::query(sql).fetch_one(self.pool()).await.map_err(db_err)?, "n")
    }

    async fn sqlite_facts(&self) -> DomainResult<StoreFacts> {
        let version = sqlx::query("SELECT sqlite_version() AS v").fetch_one(self.pool()).await.map_err(db_err)?;
        let page = self.number("SELECT page_size AS n FROM pragma_page_size").await?;
        let pages = self.number("SELECT page_count AS n FROM pragma_page_count").await?;
        let free = self.number("SELECT freelist_count AS n FROM pragma_freelist_count").await?;

        // The pages of a table and of its indexes, under the table's name.
        let rows = sqlx::query(
            "SELECT s.tbl_name AS name, CAST(SUM(d.pgsize) AS BIGINT) AS bytes, CAST(0 AS BIGINT) AS n
             FROM dbstat d JOIN sqlite_schema s ON s.name = d.name
             WHERE d.aggregate = TRUE GROUP BY s.tbl_name",
        )
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;
        let mut tables = rows.iter().map(table).collect::<DomainResult<Vec<_>>>()?;

        for t in &mut tables {
            // The name comes from the schema, never from a caller.
            let name = t.name.replace('"', "\"\"");
            t.rows = self.number(&format!("SELECT COUNT(*) AS n FROM \"{name}\"")).await?;
        }

        Ok(StoreFacts {
            engine: StoreEngine::Sqlite,
            version: text(&version, "v")?,
            size_bytes: pages * page,
            free_bytes: Some(free * page),
            wal_bytes: self.wal_bytes().await?,
            rows_estimated: false,
            tables,
        })
    }

    /// The size of the write-ahead log next to the file; `None` for a
    /// database in memory.
    async fn wal_bytes(&self) -> DomainResult<Option<u64>> {
        let r = sqlx::query("SELECT file FROM pragma_database_list WHERE name = 'main'")
            .fetch_one(self.pool())
            .await
            .map_err(db_err)?;
        let Some(file) = opt_text(&r, "file")?.filter(|f| !f.is_empty()) else { return Ok(None) };

        match tokio::fs::metadata(format!("{file}-wal")).await {
            Ok(m) => Ok(Some(m.len())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Some(0)),
            Err(e) => Err(DomainError::internal(e)),
        }
    }

    async fn postgres_facts(&self) -> DomainResult<StoreFacts> {
        let version = sqlx::query("SELECT current_setting('server_version') AS v")
            .fetch_one(self.pool())
            .await
            .map_err(db_err)?;
        let rows = sqlx::query(
            "SELECT CAST(relname AS TEXT) AS name, CAST(n_live_tup AS BIGINT) AS n,
                    CAST(pg_total_relation_size(relid) AS BIGINT) AS bytes
             FROM pg_stat_user_tables WHERE schemaname = current_schema()",
        )
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        Ok(StoreFacts {
            engine: StoreEngine::Postgres,
            version: text(&version, "v")?,
            size_bytes: self.number("SELECT CAST(pg_database_size(current_database()) AS BIGINT) AS n").await?,
            free_bytes: None,
            wal_bytes: None,
            rows_estimated: true,
            tables: rows.iter().map(table).collect::<DomainResult<Vec<_>>>()?,
        })
    }
}

#[async_trait]
impl DataStore for Store {
    async fn facts(&self) -> DomainResult<StoreFacts> {
        if self.is_sqlite { self.sqlite_facts().await } else { self.postgres_facts().await }
    }

    async fn count_history(&self, what: StoreHistory, before: Timestamp) -> DomainResult<u64> {
        let sql = match clearing(what) {
            Some(c) => format!("SELECT COUNT(*) AS n FROM ({}) old", c.old),
            None => "SELECT COUNT(*) AS n FROM observation_history WHERE received_at < $1".to_owned(),
        };

        let r = sqlx::query(&sql).bind(before.0).fetch_one(self.pool()).await.map_err(db_err)?;

        size(&r, "n")
    }

    async fn clear_history(&self, what: StoreHistory, before: Timestamp, limit: u32) -> DomainResult<u64> {
        let Some(c) = clearing(what) else {
            // One statement: the same rows go every hour once they are 7 days old.
            let done = sqlx::query("DELETE FROM observation_history WHERE received_at < $1")
                .bind(before.0)
                .execute(self.pool())
                .await
                .map_err(db_err)?;

            return Ok(done.rows_affected());
        };

        // Atomic: the ids are read in the transaction that deletes them, and
        // nothing is left behind that belongs to a deleted entry.
        let mut tx = self.begin_write().await?;
        let rows = sqlx::query(&format!("{} LIMIT {limit}", c.old))
            .bind(before.0)
            .fetch_all(&mut *tx)
            .await
            .map_err(db_err)?;
        let ids = rows.iter().map(|r| text(r, "id")).collect::<DomainResult<Vec<_>>>()?;

        if ids.is_empty() {
            return Ok(0);
        }

        let marks = (1..=ids.len()).map(|i| format!("${i}")).collect::<Vec<_>>().join(", ");

        for sql in c.deletes {
            let sql = sql.replace("{ids}", &marks);
            let mut q = sqlx::query(&sql);

            for id in &ids {
                q = q.bind(id);
            }

            q.execute(&mut *tx).await.map_err(db_err)?;
        }

        // A run whose jobs are all gone has nothing left to show.
        if what == StoreHistory::Jobs {
            sqlx::query(
                "DELETE FROM deploy_runs WHERE created_at < $1
                   AND NOT EXISTS (SELECT 1 FROM deploy_run_jobs j WHERE j.run_id = deploy_runs.id)",
            )
            .bind(before.0)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)?;

        Ok(ids.len() as u64)
    }

    async fn compact(&self) -> DomainResult<()> {
        if !self.is_sqlite {
            return Err(DomainError::Invalid("PostgreSQL reuses the room of deleted data by itself".into()));
        }

        sqlx::query("VACUUM").execute(self.pool()).await.map_err(db_err)?;

        // The new file is in the write-ahead log until a checkpoint. A reader
        // can hold it back; then a later checkpoint finishes the work.
        sqlx::query("PRAGMA wal_checkpoint(TRUNCATE)").execute(self.pool()).await.map_err(db_err)?;

        Ok(())
    }
}
