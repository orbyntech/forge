//! The deployments feed (`forge_core::deploy_feed`): release rollouts and
//! deploy runs of every service and stack in a workspace, with their
//! environment and project.

use std::collections::HashMap;

use async_trait::async_trait;
use forge_core::deploy::{DeploymentKind, DeploymentState};
use forge_core::deploy_feed::{
    DeployRun, DeployRunRepository, DeploySource, DeployTarget, DeploymentFeed, FeedEntry, FeedFilter, FeedStateCount,
    RunJobCounts,
};
use forge_core::time_buckets::TimeWindow;
use forge_core::{DeploymentId, DomainError, DomainResult, JobId};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

/// One bound value of a feed query.
enum Bind {
    S(String),
    I(i64),
}

/// Release rollouts and deploy runs in one shape. A rollout carries its
/// stored state; a run has none and counts its jobs instead (pruned jobs
/// drop out of the join). A run is finished at its jobs' last update once
/// none is queued or running.
const UNION: &str = "SELECT d.id AS id, 'release' AS source, d.workspace_id AS workspace_id,
        d.service_id AS service_id, CAST(NULL AS TEXT) AS stack_id, s.environment_id AS environment_id,
        s.name AS service_name, CAST(NULL AS TEXT) AS stack_name,
        d.state AS state, d.kind AS kind, d.release_number AS release_number,
        CAST(0 AS BIGINT) AS active, CAST(0 AS BIGINT) AS failed, CAST(0 AS BIGINT) AS cancelled,
        d.created_by AS created_by, d.created_at AS created_at, d.finished_at AS finished_at
     FROM deployments d LEFT JOIN services s ON s.id = d.service_id
   UNION ALL
   SELECT r.id, r.source, r.workspace_id, r.service_id, r.stack_id, COALESCE(s.environment_id, st.environment_id),
        s.name, st.name, CAST(NULL AS TEXT), CAST(NULL AS TEXT), CAST(NULL AS BIGINT),
        COALESCE(c.active, 0), COALESCE(c.failed, 0), COALESCE(c.cancelled, 0),
        r.created_by, r.created_at, CASE WHEN COALESCE(c.active, 0) = 0 THEN COALESCE(c.last, r.created_at) END
     FROM deploy_runs r
     LEFT JOIN services s ON s.id = r.service_id
     LEFT JOIN stacks st ON st.id = r.stack_id
     LEFT JOIN (SELECT rj.run_id AS run_id,
                  SUM(CASE WHEN j.status IN ('queued', 'running') THEN 1 ELSE 0 END) AS active,
                  SUM(CASE WHEN j.status = 'failed' THEN 1 ELSE 0 END) AS failed,
                  SUM(CASE WHEN j.status = 'cancelled' THEN 1 ELSE 0 END) AS cancelled,
                  MAX(j.updated_at) AS last
                FROM deploy_run_jobs rj JOIN jobs j ON j.id = rj.job_id
                GROUP BY rj.run_id) c ON c.run_id = r.id";

/// The union with each row's project. A deleted service or stack leaves its
/// deploys with no name, environment or project.
fn from() -> String {
    format!(" FROM ({UNION}) f LEFT JOIN environments e ON e.id = f.environment_id")
}

/// The `WHERE` clause of `f` and its binds; `with_time` adds `since` and
/// `before`.
fn where_clause(f: &FeedFilter, with_time: bool) -> (String, Vec<Bind>) {
    let mut binds = vec![Bind::S(f.workspace.to_string())];
    let mut parts = vec!["f.workspace_id = $1".to_owned()];
    let texts = [
        ("e.project_id =", f.project.map(|p| p.to_string())),
        ("f.environment_id =", f.environment.map(|e| e.to_string())),
        ("f.service_id =", f.service.map(|s| s.to_string())),
    ];

    for (cond, value) in texts {
        if let Some(v) = value {
            binds.push(Bind::S(v));
            parts.push(format!("{cond} ${}", binds.len()));
        }
    }

    if with_time {
        for (cond, value) in [("f.created_at >=", f.since), ("f.created_at <", f.before)] {
            if let Some(v) = value {
                binds.push(Bind::I(v.0));
                parts.push(format!("{cond} ${}", binds.len()));
            }
        }
    }

    (format!(" WHERE {}", parts.join(" AND ")), binds)
}

fn bind_all<'q>(
    mut q: sqlx::query::Query<'q, sqlx::Any, sqlx::any::AnyArguments<'q>>,
    binds: Vec<Bind>,
) -> sqlx::query::Query<'q, sqlx::Any, sqlx::any::AnyArguments<'q>> {
    for b in binds {
        q = match b {
            Bind::S(s) => q.bind(s),
            Bind::I(i) => q.bind(i),
        };
    }

    q
}

fn state_of(raw: &str) -> DomainResult<DeploymentState> {
    DeploymentState::parse(raw).ok_or_else(|| DomainError::Internal(format!("deployment state {raw}")))
}

/// A row's state: a rollout's stored one, a run's from its jobs.
fn row_state(r: &AnyRow, source: DeploySource) -> DomainResult<DeploymentState> {
    if source == DeploySource::Release {
        return state_of(&text(r, "state")?);
    }

    let counts = RunJobCounts { active: int(r, "active")?, failed: int(r, "failed")?, cancelled: int(r, "cancelled")? };

    Ok(counts.state())
}

fn entry_row(r: &AnyRow) -> DomainResult<FeedEntry> {
    let source = enum_col(r, "source", DeploySource::parse)?;
    let kind = opt_text(r, "kind")?
        .map(|k| DeploymentKind::parse(&k).ok_or_else(|| DomainError::Internal(format!("deployment kind {k}"))))
        .transpose()?;

    Ok(FeedEntry {
        id: parsed(r, "id")?,
        source,
        service_id: opt_parsed(r, "service_id")?,
        service_name: opt_text(r, "service_name")?,
        stack_id: opt_parsed(r, "stack_id")?,
        stack_name: opt_text(r, "stack_name")?,
        environment_id: opt_parsed(r, "environment_id")?,
        project_id: opt_parsed(r, "project_id")?,
        state: row_state(r, source)?,
        kind,
        release_number: opt_int(r, "release_number")?,
        jobs: Vec::new(),
        created_by: parsed(r, "created_by")?,
        created_at: ts(r, "created_at")?,
        finished_at: opt_ts(r, "finished_at")?,
    })
}

impl Store {
    /// The jobs of the runs among `entries`, in submission order; one query.
    async fn fill_run_jobs(&self, entries: &mut [FeedEntry]) -> DomainResult<()> {
        let runs: Vec<String> =
            entries.iter().filter(|e| e.source != DeploySource::Release).map(|e| e.id.to_string()).collect();

        if runs.is_empty() {
            return Ok(());
        }

        let marks: Vec<String> = (1..=runs.len()).map(|i| format!("${i}")).collect();
        let sql = format!(
            "SELECT run_id, job_id FROM deploy_run_jobs WHERE run_id IN ({}) ORDER BY run_id, seq",
            marks.join(", ")
        );
        let binds = runs.into_iter().map(Bind::S).collect();
        let rows = bind_all(sqlx::query(&sql), binds).fetch_all(self.pool()).await.map_err(db_err)?;
        let mut by_run: HashMap<DeploymentId, Vec<JobId>> = HashMap::new();

        for r in &rows {
            by_run.entry(parsed(r, "run_id")?).or_default().push(parsed(r, "job_id")?);
        }

        for e in entries {
            if let Some(jobs) = by_run.remove(&e.id) {
                e.jobs = jobs;
            }
        }

        Ok(())
    }
}

#[async_trait]
impl DeploymentFeed for Store {
    async fn feed(&self, f: &FeedFilter) -> DomainResult<Vec<FeedEntry>> {
        let (clause, mut binds) = where_clause(f, true);
        binds.push(Bind::I(i64::from(f.limit.clamp(1, 500))));
        let sql = format!(
            "SELECT f.*, e.project_id AS project_id{from}{clause} ORDER BY f.created_at DESC, f.id DESC LIMIT ${}",
            binds.len(),
            from = from(),
        );
        let rows = bind_all(sqlx::query(&sql), binds).fetch_all(self.pool()).await.map_err(db_err)?;
        let mut entries = rows.iter().map(entry_row).collect::<DomainResult<Vec<_>>>()?;
        self.fill_run_jobs(&mut entries).await?;

        Ok(entries)
    }

    async fn feed_counts(&self, f: &FeedFilter, w: &TimeWindow) -> DomainResult<Vec<FeedStateCount>> {
        let (clause, mut binds) = where_clause(f, false);
        binds.push(Bind::I(w.from.0));
        let from_p = binds.len();
        binds.push(Bind::I(w.step_ms.max(1)));
        let step_p = binds.len();

        // Runs group by whether a job is active, failed or cancelled: enough
        // to derive their state.
        let sql = format!(
            "SELECT (f.created_at - ${from_p}) / ${step_p} AS bucket, f.source AS source, f.state AS state,
                    CAST(CASE WHEN f.active > 0 THEN 1 ELSE 0 END AS BIGINT) AS active,
                    CAST(CASE WHEN f.failed > 0 THEN 1 ELSE 0 END AS BIGINT) AS failed,
                    CAST(CASE WHEN f.cancelled > 0 THEN 1 ELSE 0 END AS BIGINT) AS cancelled,
                    COUNT(*) AS n
             {from}{clause} AND f.created_at >= ${from_p} GROUP BY 1, 2, 3, 4, 5, 6 ORDER BY 1",
            from = from(),
        );
        let rows = bind_all(sqlx::query(&sql), binds).fetch_all(self.pool()).await.map_err(db_err)?;

        rows.iter()
            .map(|r| {
                Ok(FeedStateCount {
                    bucket: int(r, "bucket")?,
                    state: row_state(r, enum_col(r, "source", DeploySource::parse)?)?,
                    count: int(r, "n")?,
                })
            })
            .collect()
    }
}

#[async_trait]
impl DeployRunRepository for Store {
    async fn insert_run(&self, run: &DeployRun) -> DomainResult<()> {
        let (service, stack) = match run.target {
            DeployTarget::Service(id) => (Some(id.to_string()), None),
            DeployTarget::Stack(id) => (None, Some(id.to_string())),
        };

        // The run and its jobs in one transaction.
        let mut tx = self.pool().begin().await.map_err(db_err)?;
        sqlx::query(
            "INSERT INTO deploy_runs (id, workspace_id, source, service_id, stack_id, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7)",
        )
        .bind(run.id.to_string())
        .bind(run.workspace.to_string())
        .bind(run.source.as_str())
        .bind(service)
        .bind(stack)
        .bind(run.created_by.to_string())
        .bind(run.created_at.0)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

        for (seq, job) in (0_i64..).zip(&run.jobs) {
            sqlx::query("INSERT INTO deploy_run_jobs (run_id, seq, job_id) VALUES ($1, $2, $3)")
                .bind(run.id.to_string())
                .bind(seq)
                .bind(job.to_string())
                .execute(&mut *tx)
                .await
                .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)
    }
}
