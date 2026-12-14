//! Enrollment tokens: the one-time secrets new nodes enroll with, their
//! targets, and revoked agent certificates.

use async_trait::async_trait;
use forge_core::model::{EnrollmentToken, PendingEnrollmentToken};
use forge_core::ports::EnrollmentRepository;
use forge_core::*;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn token_row(r: &AnyRow) -> DomainResult<EnrollmentToken> {
    Ok(EnrollmentToken {
        id: text(r, "id")?,
        workspace_id: parsed(r, "workspace_id")?,
        environment_id: opt_parsed(r, "environment_id")?,
        token_hash: text(r, "token_hash")?,
        created_by: text(r, "created_by")?.parse().map_err(DomainError::Internal)?,
        expires_at: ts(r, "expires_at")?,
        used_at: opt_ts(r, "used_at")?,
        server_id: opt_parsed(r, "server_id")?,
    })
}

#[async_trait]
impl EnrollmentRepository for Store {
    async fn create_token(&self, t: &EnrollmentToken) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO enrollment_tokens (id, workspace_id, environment_id, token_hash, created_by, expires_at, used_at, server_id)
             VALUES ($1, $2, $3, $4, $5, $6, NULL, NULL)",
        )
        .bind(&t.id)
        .bind(t.workspace_id.to_string())
        .bind(t.environment_id.map(|e| e.to_string()))
        .bind(&t.token_hash)
        .bind(t.created_by.to_string())
        .bind(t.expires_at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn consume_token(
        &self,
        token_hash: &str,
        now: Timestamp,
        server: ServerId,
    ) -> DomainResult<Option<EnrollmentToken>> {
        // Single statement: only one concurrent caller can flip `used_at`.
        let r = sqlx::query(
            "UPDATE enrollment_tokens SET used_at = $1, server_id = $2
             WHERE token_hash = $3 AND used_at IS NULL AND expires_at > $1
             RETURNING *",
        )
        .bind(now.0)
        .bind(server.to_string())
        .bind(token_hash)
        .fetch_optional(self.pool())
        .await
        .map_err(db_err)?;
        r.as_ref().map(token_row).transpose()
    }

    async fn revoke_certificate(&self, serial: &str, server: ServerId, at: Timestamp) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO revoked_certificates (serial, server_id, revoked_at) VALUES ($1, $2, $3)
             ON CONFLICT (serial) DO NOTHING",
        )
        .bind(serial)
        .bind(server.to_string())
        .bind(at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn get_token(&self, id: &str) -> DomainResult<Option<EnrollmentToken>> {
        let r = sqlx::query("SELECT * FROM enrollment_tokens WHERE id = $1")
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(token_row).transpose()
    }

    async fn put_enrollment_target(
        &self,
        token_id: &str,
        cluster: Option<ClusterId>,
        hostname: Option<&str>,
        at: Timestamp,
    ) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO enrollment_targets (token_id, cluster_id, hostname, created_at) VALUES ($1, $2, $3, $4)
             ON CONFLICT (token_id) DO UPDATE SET cluster_id = $2, hostname = $3",
        )
        .bind(token_id)
        .bind(cluster.map(|c| c.to_string()))
        .bind(hostname.map(str::to_owned))
        .bind(at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;
        Ok(())
    }

    async fn get_enrollment_target(&self, token_id: &str) -> DomainResult<Option<(Option<ClusterId>, Option<String>)>> {
        let r = sqlx::query("SELECT cluster_id, hostname FROM enrollment_targets WHERE token_id = $1")
            .bind(token_id)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(|r| Ok((opt_parsed(r, "cluster_id")?, opt_text(r, "hostname")?))).transpose()
    }

    async fn find_token_by_hash(&self, token_hash: &str) -> DomainResult<Option<EnrollmentToken>> {
        let r = sqlx::query("SELECT * FROM enrollment_tokens WHERE token_hash = $1")
            .bind(token_hash)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        r.as_ref().map(token_row).transpose()
    }

    async fn is_certificate_revoked(&self, serial: &str) -> DomainResult<bool> {
        let r = sqlx::query("SELECT serial FROM revoked_certificates WHERE serial = $1")
            .bind(serial)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;
        Ok(r.is_some())
    }

    async fn list_pending_tokens(
        &self,
        workspace: WorkspaceId,
        now: Timestamp,
        limit: u32,
    ) -> DomainResult<Vec<PendingEnrollmentToken>> {
        let rows = sqlx::query(
            "SELECT t.*, g.cluster_id AS target_cluster, g.hostname AS target_hostname
             FROM enrollment_tokens t LEFT JOIN enrollment_targets g ON g.token_id = t.id
             WHERE t.workspace_id = $1 AND t.used_at IS NULL AND t.expires_at > $2
             ORDER BY t.expires_at DESC LIMIT $3",
        )
        .bind(workspace.to_string())
        .bind(now.0)
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter()
            .map(|r| {
                Ok(PendingEnrollmentToken {
                    token: token_row(r)?,
                    cluster_id: opt_parsed(r, "target_cluster")?,
                    hostname: opt_text(r, "target_hostname")?,
                })
            })
            .collect()
    }

    async fn expire_token(&self, id: &str, now: Timestamp) -> DomainResult<bool> {
        // Single statement: a token consumed at the same moment stays used.
        let r = sqlx::query(
            "UPDATE enrollment_tokens SET expires_at = $1 WHERE id = $2 AND used_at IS NULL AND expires_at > $1",
        )
        .bind(now.0)
        .bind(id)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(r.rows_affected() > 0)
    }
}
