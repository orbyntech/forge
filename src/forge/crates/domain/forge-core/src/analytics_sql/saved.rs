//! Queries on the analytics store saved under a name. They are shared: every
//! administrator who may query the store sees and changes the same list.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{AnalyticsQueryId, DomainError, DomainResult, Timestamp};

/// Most saved queries.
pub const MAX_QUERIES: usize = 200;
/// Longest name, in characters.
pub const MAX_QUERY_NAME_CHARS: usize = 80;
/// Longest statement, in bytes.
pub const MAX_SQL_BYTES: usize = 20_000;

/// One saved query.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AnalyticsQuery {
    pub id: AnalyticsQueryId,
    pub name: String,
    pub sql: String,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}

/// Checks a name: 1 to [`MAX_QUERY_NAME_CHARS`] characters on one line.
pub fn validate_query_name(name: &str) -> DomainResult<String> {
    let n = name.trim();

    if n.is_empty() || n.chars().count() > MAX_QUERY_NAME_CHARS || n.chars().any(char::is_control) {
        return Err(DomainError::Invalid(format!(
            "a query name is 1 to {MAX_QUERY_NAME_CHARS} characters on one line"
        )));
    }

    Ok(n.to_owned())
}

/// Checks the size of a statement; the engine checks the SQL when it runs.
pub fn validate_sql(sql: &str) -> DomainResult<()> {
    if sql.trim().is_empty() {
        return Err(DomainError::Invalid("write a query first".into()));
    }

    if sql.len() > MAX_SQL_BYTES {
        return Err(DomainError::Invalid(format!("a query is at most {MAX_SQL_BYTES} bytes")));
    }

    Ok(())
}

/// What [`AnalyticsQueryRepository::create_query`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryCreated {
    Created,
    /// A query with that name exists.
    NameTaken,
    /// `max` queries are stored already.
    Full,
}

#[async_trait]
pub trait AnalyticsQueryRepository: Send + Sync + std::fmt::Debug {
    /// Every saved query by name (at most [`MAX_QUERIES`]).
    async fn list_queries(&self) -> DomainResult<Vec<AnalyticsQuery>>;
    async fn get_query(&self, id: AnalyticsQueryId) -> DomainResult<Option<AnalyticsQuery>>;
    /// Stores a query unless the name is taken or `max` are stored. One
    /// statement, so two concurrent creates can't pass the cap.
    async fn create_query(&self, q: &AnalyticsQuery, max: usize) -> DomainResult<QueryCreated>;
    /// Replaces name and SQL; `Ok(false)` if there is no such query,
    /// `Err(Conflict)` if the new name is taken.
    async fn update_query(&self, q: &AnalyticsQuery) -> DomainResult<bool>;
    /// `false` if there was none.
    async fn delete_query(&self, id: AnalyticsQueryId) -> DomainResult<bool>;
}
