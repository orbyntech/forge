//! Login grants and what report-only mode found (D-333).

use async_trait::async_trait;
use forge_core::login_grants::*;
use forge_core::{DomainError, DomainResult, LoginGrantId, UserId};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn list(r: &AnyRow, col: &str) -> DomainResult<Vec<String>> {
    serde_json::from_value(json(r, col)?).map_err(DomainError::internal)
}

fn grant(r: &AnyRow) -> DomainResult<LoginGrant> {
    let grantee = match (opt_parsed(r, "user_id")?, opt_parsed(r, "group_id")?) {
        (Some(u), None) => Grantee::User(u),
        (None, Some(g)) => Grantee::Group(g),
        _ => return Err(DomainError::internal("a login grant names exactly one user or group")),
    };

    Ok(LoginGrant {
        id: parsed(r, "id")?,
        grantee,
        scope: parsed(r, "scope")?,
        accounts: list(r, "accounts")?,
        any_account: flag(r, "any_account")?,
        default_account: opt_text(r, "default_account")?,
        commands: list(r, "commands")?,
        ssh_tunnel: flag(r, "ssh_tunnel")?,
        expires_at: opt_ts(r, "expires_at")?,
        created_by: text(r, "created_by")?,
        created_at: ts(r, "created_at")?,
    })
}

fn finding(r: &AnyRow) -> DomainResult<LoginFinding> {
    Ok(LoginFinding {
        user_id: parsed(r, "user_id")?,
        server_id: parsed(r, "server_id")?,
        account: text(r, "account")?,
        reason: enum_col(r, "reason", LoginRefusal::parse)?,
        count: u64::from(u32_col(r, "count")?),
        first_at: ts(r, "first_at")?,
        last_at: ts(r, "last_at")?,
    })
}

#[async_trait]
impl LoginGrantRepository for Store {
    async fn login_grants(&self) -> DomainResult<Vec<LoginGrant>> {
        let rows = sqlx::query("SELECT * FROM login_grants ORDER BY created_at, id")
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;

        rows.iter().map(grant).collect()
    }

    async fn login_grants_of(&self, user: UserId) -> DomainResult<Vec<LoginGrant>> {
        let rows = sqlx::query(
            "SELECT * FROM login_grants
             WHERE user_id = $1 OR group_id IN (SELECT group_id FROM access_group_members WHERE user_id = $1)
             ORDER BY created_at, id",
        )
        .bind(user.to_string())
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(grant).collect()
    }

    async fn get_login_grant(&self, id: LoginGrantId) -> DomainResult<Option<LoginGrant>> {
        let row = sqlx::query("SELECT * FROM login_grants WHERE id = $1")
            .bind(id.to_string())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        row.as_ref().map(grant).transpose()
    }

    async fn add_login_grant(&self, g: &LoginGrant) -> DomainResult<()> {
        let (user, group) = match g.grantee {
            Grantee::User(u) => (Some(u.to_string()), None),
            Grantee::Group(x) => (None, Some(x.to_string())),
        };

        sqlx::query(
            "INSERT INTO login_grants (id, user_id, group_id, scope, accounts, any_account, default_account, commands,
             ssh_tunnel, expires_at, created_by, created_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12)",
        )
        .bind(g.id.to_string())
        .bind(user)
        .bind(group)
        .bind(g.scope.to_string())
        .bind(serde_json::to_string(&g.accounts).map_err(DomainError::internal)?)
        .bind(b(g.any_account))
        .bind(g.default_account.clone())
        .bind(serde_json::to_string(&g.commands).map_err(DomainError::internal)?)
        .bind(b(g.ssh_tunnel))
        .bind(g.expires_at.map(|t| t.0))
        .bind(&g.created_by)
        .bind(g.created_at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn delete_login_grant(&self, id: LoginGrantId) -> DomainResult<bool> {
        let r = sqlx::query("DELETE FROM login_grants WHERE id = $1")
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(r.rows_affected() > 0)
    }

    async fn add_login_finding(&self, u: &Unmatched) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO login_grant_findings (user_id, server_id, account, reason, count, first_at, last_at)
             VALUES ($1, $2, $3, $4, 1, $5, $5)
             ON CONFLICT (user_id, server_id, account, reason)
             DO UPDATE SET count = login_grant_findings.count + 1, last_at = $5",
        )
        .bind(u.user_id.to_string())
        .bind(u.server_id.to_string())
        .bind(&u.account)
        .bind(u.reason.as_str())
        .bind(u.at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn login_findings(&self, limit: u32) -> DomainResult<Vec<LoginFinding>> {
        let rows = sqlx::query(
            "SELECT * FROM login_grant_findings ORDER BY last_at DESC, user_id, server_id, account, reason LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(finding).collect()
    }

    async fn clear_login_findings(&self) -> DomainResult<()> {
        sqlx::query("DELETE FROM login_grant_findings").execute(self.pool()).await.map_err(db_err)?;

        Ok(())
    }
}
