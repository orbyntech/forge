//! Releases: what a deployment brings to a service (#73).

use async_trait::async_trait;
use forge_core::deploy::{Release, ReleaseRepository};
use forge_core::model::EnvVar;
use forge_core::*;
use serde::{Deserialize, Serialize};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

/// A release's env as stored: unlike [`EnvVar`]'s own form, it keeps the
/// sealed values (they never leave the store through the API).
#[derive(Serialize, Deserialize)]
struct StoredEnv {
    key: String,
    #[serde(default)]
    value: Option<String>,
    #[serde(default)]
    secret: bool,
    #[serde(default)]
    sealed: Option<String>,
}

fn env_db(env: &[EnvVar]) -> DomainResult<String> {
    let rows: Vec<StoredEnv> = env
        .iter()
        .map(|e| StoredEnv { key: e.key.clone(), value: e.value.clone(), secret: e.secret, sealed: e.sealed.clone() })
        .collect();
    serde_json::to_string(&rows).map_err(DomainError::internal)
}

fn env_col(r: &AnyRow) -> DomainResult<Vec<EnvVar>> {
    let rows: Vec<StoredEnv> = serde_json::from_str(&text(r, "env")?).map_err(DomainError::internal)?;
    Ok(rows.into_iter().map(|e| EnvVar { key: e.key, value: e.value, secret: e.secret, sealed: e.sealed }).collect())
}

fn release_row(r: &AnyRow, with_source: bool) -> DomainResult<Release> {
    Ok(Release {
        id: parsed(r, "id")?,
        service_id: parsed(r, "service_id")?,
        workspace_id: parsed(r, "workspace_id")?,
        number: int(r, "number")?,
        spec: json(r, "spec")?,
        env: env_col(r)?,
        artifact: json(r, "artifact")?,
        policy: json(r, "policy")?,
        source: if with_source { opt_text(r, "source")? } else { None },
        source_sha256: opt_text(r, "source_sha256")?,
        description: text(r, "description")?,
        created_by: parsed(r, "created_by")?,
        created_at: ts(r, "created_at")?,
    })
}

const RELEASE_COLS: &str = "id, service_id, workspace_id, number, spec, env, artifact, policy, source_sha256, description, \
                            created_by, created_at";

#[async_trait]
impl ReleaseRepository for Store {
    async fn create_release(&self, rel: &Release) -> DomainResult<i64> {
        // The number comes from the table in the same statement; a concurrent
        // insert of the same number fails on UNIQUE (service_id, number), and the
        // caller retries.
        let r = sqlx::query(
            "INSERT INTO releases (id, service_id, workspace_id, number, spec, env, artifact, policy, source, source_sha256,
                                   description, created_by, created_at)
             SELECT $1, $2, $3, COALESCE(MAX(number), 0) + 1, $4, $5, $6, $7, $8, $9, $10, $11, $12
             FROM releases WHERE service_id = $2
             RETURNING number",
        )
        .bind(rel.id.to_string())
        .bind(rel.service_id.to_string())
        .bind(rel.workspace_id.to_string())
        .bind(rel.spec.to_string())
        .bind(env_db(&rel.env)?)
        .bind(rel.artifact.to_string())
        .bind(rel.policy.to_string())
        .bind(rel.source.clone())
        .bind(rel.source_sha256.clone())
        .bind(&rel.description)
        .bind(rel.created_by.to_string())
        .bind(rel.created_at.0)
        .fetch_one(self.pool())
        .await
        .map_err(db_err)?;
        int(&r, "number")
    }

    async fn get_release(&self, id: ReleaseId) -> DomainResult<Option<Release>> {
        let r = sqlx::query("SELECT * FROM releases WHERE id = $1")
            .bind(id.to_string())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(|r| release_row(r, true)).transpose()
    }

    async fn release_by_number(&self, app: ServiceId, number: i64) -> DomainResult<Option<Release>> {
        let r = sqlx::query("SELECT * FROM releases WHERE service_id = $1 AND number = $2")
            .bind(app.to_string())
            .bind(number)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(|r| release_row(r, true)).transpose()
    }

    async fn list_releases(&self, app: ServiceId, limit: u32) -> DomainResult<Vec<Release>> {
        let rows = sqlx::query(&format!(
            "SELECT {RELEASE_COLS} FROM releases WHERE service_id = $1 ORDER BY number DESC LIMIT $2"
        ))
        .bind(app.to_string())
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;
        rows.iter().map(|r| release_row(r, false)).collect()
    }

    async fn set_release_artifact(&self, id: ReleaseId, artifact: &serde_json::Value) -> DomainResult<()> {
        sqlx::query("UPDATE releases SET artifact = $2 WHERE id = $1")
            .bind(id.to_string())
            .bind(artifact.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;
        Ok(())
    }

    async fn prune_releases(&self, app: ServiceId, keep: u32, except: &[i64]) -> DomainResult<u64> {
        let numbers: Vec<i64> = sqlx::query("SELECT number FROM releases WHERE service_id = $1 ORDER BY number DESC")
            .bind(app.to_string())
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?
            .iter()
            .map(|r| int(r, "number"))
            .collect::<DomainResult<_>>()?;
        let mut deleted = 0;

        for n in numbers.into_iter().skip(keep as usize).filter(|n| !except.contains(n)) {
            let r = sqlx::query("DELETE FROM releases WHERE service_id = $1 AND number = $2")
                .bind(app.to_string())
                .bind(n)
                .execute(self.pool())
                .await
                .map_err(db_err)?;
            deleted += r.rows_affected();
        }

        Ok(deleted)
    }
}
