//! The deployments feed (`forge_core::deploy_feed`): deployments of every
//! service in a workspace with their service's environment and project.

use async_trait::async_trait;
use forge_core::deploy::{DeploymentKind, DeploymentState};
use forge_core::deploy_feed::{DeploymentFeed, FeedEntry, FeedFilter, FeedStateCount};
use forge_core::time_buckets::TimeWindow;
use forge_core::{DomainError, DomainResult};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

/// One bound value of a feed query.
enum Bind {
    S(String),
    I(i64),
}

/// Deployments joined to their service and its environment. A deleted
/// service leaves its deployments with no name, environment or project.
const FROM: &str = " FROM deployments d
     LEFT JOIN services s ON s.id = d.service_id
     LEFT JOIN environments e ON e.id = s.environment_id";

/// The `WHERE` clause of `f` and its binds; `with_time` adds `since` and
/// `before`.
fn where_clause(f: &FeedFilter, with_time: bool) -> (String, Vec<Bind>) {
    let mut binds = vec![Bind::S(f.workspace.to_string())];
    let mut parts = vec!["d.workspace_id = $1".to_owned()];
    let texts = [
        ("e.project_id =", f.project.map(|p| p.to_string())),
        ("s.environment_id =", f.environment.map(|e| e.to_string())),
        ("d.service_id =", f.service.map(|s| s.to_string())),
    ];

    for (cond, value) in texts {
        if let Some(v) = value {
            binds.push(Bind::S(v));
            parts.push(format!("{cond} ${}", binds.len()));
        }
    }

    if with_time {
        for (cond, value) in [("d.created_at >=", f.since), ("d.created_at <", f.before)] {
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

fn entry_row(r: &AnyRow) -> DomainResult<FeedEntry> {
    let kind = text(r, "kind")?;

    Ok(FeedEntry {
        id: parsed(r, "id")?,
        service_id: parsed(r, "service_id")?,
        service_name: opt_text(r, "service_name")?,
        environment_id: opt_parsed(r, "environment_id")?,
        project_id: opt_parsed(r, "project_id")?,
        state: state_of(&text(r, "state")?)?,
        kind: DeploymentKind::parse(&kind).ok_or_else(|| DomainError::Internal(format!("deployment kind {kind}")))?,
        release_number: int(r, "release_number")?,
        created_by: parsed(r, "created_by")?,
        created_at: ts(r, "created_at")?,
        finished_at: opt_ts(r, "finished_at")?,
    })
}

#[async_trait]
impl DeploymentFeed for Store {
    async fn feed(&self, f: &FeedFilter) -> DomainResult<Vec<FeedEntry>> {
        let (clause, mut binds) = where_clause(f, true);
        binds.push(Bind::I(i64::from(f.limit.clamp(1, 500))));
        let sql = format!(
            "SELECT d.id, d.service_id, d.state, d.kind, d.release_number, d.created_by, d.created_at, d.finished_at,
                    s.name AS service_name, s.environment_id AS environment_id, e.project_id AS project_id
             {FROM}{clause} ORDER BY d.created_at DESC, d.id DESC LIMIT ${}",
            binds.len()
        );
        let rows = bind_all(sqlx::query(&sql), binds).fetch_all(self.pool()).await.map_err(db_err)?;

        rows.iter().map(entry_row).collect()
    }

    async fn feed_counts(&self, f: &FeedFilter, w: &TimeWindow) -> DomainResult<Vec<FeedStateCount>> {
        let (clause, mut binds) = where_clause(f, false);
        binds.push(Bind::I(w.from.0));
        let from_p = binds.len();
        binds.push(Bind::I(w.step_ms.max(1)));
        let step_p = binds.len();
        let sql = format!(
            "SELECT (d.created_at - ${from_p}) / ${step_p} AS bucket, d.state AS state, COUNT(*) AS n
             {FROM}{clause} AND d.created_at >= ${from_p} GROUP BY 1, 2 ORDER BY 1"
        );
        let rows = bind_all(sqlx::query(&sql), binds).fetch_all(self.pool()).await.map_err(db_err)?;

        rows.iter()
            .map(|r| {
                Ok(FeedStateCount {
                    bucket: int(r, "bucket")?,
                    state: state_of(&text(r, "state")?)?,
                    count: int(r, "n")?,
                })
            })
            .collect()
    }
}
