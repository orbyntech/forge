//! Deleting a person account and the rows only it holds.
//!
//! Every foreign key to `users(id)` is handled here: a blocker refuses the
//! delete with a clear `Conflict`, an owned row goes with the account, or
//! the key is declared cascading or impossible for a person. A store test
//! reads the schema and fails when a new key is in none of these lists, so
//! a delete never ends in a foreign-key error (a 500).

use forge_core::{DomainError, DomainResult, UserId};

use crate::{Store, db_err};

/// `(table, column, reason)`: rows that refuse the delete, because other
/// people or Cedar policies depend on them. Moved or removed by hand first.
const BLOCKERS: [(&str, &str, &str); 3] = [
    ("service_accounts", "owner_id", "the user owns service accounts; give them another owner or delete them first"),
    ("profile_assignments", "user_id", "the user has access profile assignments; remove them first"),
    ("access_group_members", "user_id", "the user is in access groups; remove them from the groups first"),
];

/// Tables whose `user_id` rows go with the account, children first.
const OWNED: [&str; 12] = [
    "sessions",
    "oauth_codes",
    "api_keys",
    "passkeys",
    "approvals",
    "agent_connections",
    "tunnels",
    "tunnel_grants",
    "user_pins",
    "log_signals",
    "password_resets",
    "role_bindings",
];

/// `(table, column)` keys a person's delete never meets: a service
/// account's own user row is not a person.
const NOT_FOR_PERSONS: [(&str, &str); 1] = [("service_accounts", "user_id")];

/// Every `(table, column)` the delete handles, for the schema test.
#[must_use]
pub fn handled_user_references() -> Vec<(&'static str, &'static str)> {
    BLOCKERS
        .iter()
        .map(|(t, c, _)| (*t, *c))
        .chain(OWNED.iter().map(|t| (*t, "user_id")))
        .chain(NOT_FOR_PERSONS)
        .collect()
}

/// Deletes person `id` in one transaction (see
/// `UserRepository::delete_user`).
pub(crate) async fn delete_user(store: &Store, id: UserId) -> DomainResult<()> {
    let uid = id.to_string();
    let mut tx = store.pool().begin().await.map_err(db_err)?;

    // Table and column names are the constants above, never input.
    for (table, column, reason) in BLOCKERS {
        let sql = format!("SELECT COUNT(*) FROM {table} WHERE {column} = $1");
        let n: i64 = sqlx::query_scalar(&sql).bind(&uid).fetch_one(&mut *tx).await.map_err(db_err)?;

        if n > 0 {
            return Err(DomainError::Conflict(reason.into()));
        }
    }

    for table in OWNED {
        let sql = format!("DELETE FROM {table} WHERE user_id = $1");
        sqlx::query(&sql).bind(&uid).execute(&mut *tx).await.map_err(db_err)?;
    }

    let r = sqlx::query("DELETE FROM users WHERE id = $1 AND kind = 'person'")
        .bind(&uid)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;

    if r.rows_affected() == 0 {
        return Err(DomainError::NotFound(format!("user {id}")));
    }

    tx.commit().await.map_err(db_err)
}
