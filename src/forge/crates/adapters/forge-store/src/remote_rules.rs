//! Rules for commands on nodes (D-336).

use async_trait::async_trait;
use forge_core::remote_rules::*;
use forge_core::{DomainError, DomainResult, RemoteRuleId, WorkspaceId};
use serde::Serialize;
use serde::de::DeserializeOwned;
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

fn read<T: DeserializeOwned>(r: &AnyRow, col: &str) -> DomainResult<T> {
    serde_json::from_value(json(r, col)?).map_err(DomainError::internal)
}

pub(crate) fn write<T: Serialize>(value: &T) -> DomainResult<String> {
    serde_json::to_string(value).map_err(DomainError::internal)
}

fn rule(r: &AnyRow) -> DomainResult<RemoteRule> {
    let hours = opt_text(r, "hours")?.map(|h| serde_json::from_str(&h).map_err(DomainError::internal)).transpose()?;

    Ok(RemoteRule {
        id: parsed(r, "id")?,
        workspace_id: parsed(r, "workspace_id")?,
        name: text(r, "name")?,
        enabled: flag(r, "enabled")?,
        scope: parsed(r, "scope")?,
        protected_only: flag(r, "protected_only")?,
        who: read(r, "who")?,
        accounts: read(r, "accounts")?,
        hours,
        matches: read(r, "matches")?,
        result: enum_col(r, "result", RuleResult::parse)?,
        approvers: u8::try_from(int(r, "approvers")?).map_err(DomainError::internal)?,
        approver_group: opt_parsed(r, "approver_group")?,
        keep_output: flag(r, "keep_output")?,
        created_by: text(r, "created_by")?,
        created_at: ts(r, "created_at")?,
        updated_at: ts(r, "updated_at")?,
    })
}

#[async_trait]
impl RemoteRuleRepository for Store {
    async fn remote_rules(&self, workspace: WorkspaceId) -> DomainResult<Vec<RemoteRule>> {
        let rows = sqlx::query("SELECT * FROM remote_rules WHERE workspace_id = $1 ORDER BY created_at, id")
            .bind(workspace.to_string())
            .fetch_all(self.pool())
            .await
            .map_err(db_err)?;

        rows.iter().map(rule).collect()
    }

    async fn get_remote_rule(&self, id: RemoteRuleId) -> DomainResult<Option<RemoteRule>> {
        let row = sqlx::query("SELECT * FROM remote_rules WHERE id = $1")
            .bind(id.to_string())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        row.as_ref().map(rule).transpose()
    }

    async fn add_remote_rules(&self, rules: &[RemoteRule]) -> DomainResult<()> {
        // Atomic: half of a set would say less than it seems to.
        let mut tx = self.pool().begin().await.map_err(db_err)?;

        for r in rules {
            sqlx::query(
                "INSERT INTO remote_rules (id, workspace_id, name, enabled, scope, protected_only, who, accounts,
                 hours, matches, result, approvers, approver_group, created_by, created_at, updated_at, keep_output)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17)",
            )
            .bind(r.id.to_string())
            .bind(r.workspace_id.to_string())
            .bind(&r.name)
            .bind(b(r.enabled))
            .bind(r.scope.to_string())
            .bind(b(r.protected_only))
            .bind(write(&r.who)?)
            .bind(write(&r.accounts)?)
            .bind(r.hours.as_ref().map(write).transpose()?)
            .bind(write(&r.matches)?)
            .bind(r.result.as_str())
            .bind(i64::from(r.approvers))
            .bind(r.approver_group.map(|g| g.to_string()))
            .bind(&r.created_by)
            .bind(r.created_at.0)
            .bind(r.updated_at.0)
            .bind(b(r.keep_output))
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        }

        tx.commit().await.map_err(db_err)
    }

    async fn save_remote_rule(&self, r: &RemoteRule) -> DomainResult<bool> {
        let done = sqlx::query(
            "UPDATE remote_rules SET name = $2, enabled = $3, scope = $4, protected_only = $5, who = $6,
             accounts = $7, hours = $8, matches = $9, result = $10, approvers = $11, approver_group = $12,
             updated_at = $13, keep_output = $14 WHERE id = $1",
        )
        .bind(r.id.to_string())
        .bind(&r.name)
        .bind(b(r.enabled))
        .bind(r.scope.to_string())
        .bind(b(r.protected_only))
        .bind(write(&r.who)?)
        .bind(write(&r.accounts)?)
        .bind(r.hours.as_ref().map(write).transpose()?)
        .bind(write(&r.matches)?)
        .bind(r.result.as_str())
        .bind(i64::from(r.approvers))
        .bind(r.approver_group.map(|g| g.to_string()))
        .bind(r.updated_at.0)
        .bind(b(r.keep_output))
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }

    async fn remove_remote_rule(&self, id: RemoteRuleId) -> DomainResult<bool> {
        let done = sqlx::query("DELETE FROM remote_rules WHERE id = $1")
            .bind(id.to_string())
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }
}
