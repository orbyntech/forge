//! SQL on the analytics store for administrators, and the queries they save
//! (D-297). The API handler authorizes and audits.

use std::sync::Arc;

use forge_core::analytics::AnalyticsError;
use forge_core::analytics_sql::{
    AnalyticsQuery, AnalyticsQueryRepository, AnalyticsSql, DEFAULT_ROWS, ExportChunks, ExportFormat, ExportScope,
    LogExport, MAX_QUERIES, MAX_ROWS, QueryCreated, ServiceLogs, SqlOutcome, SqlRequest, StorageStats,
    validate_query_name, validate_sql,
};
use forge_core::logs::SearchLimits;
use forge_core::{AnalyticsQueryId, Clock, DomainError};

/// Audit action: a `SELECT` ran on the analytics store.
pub const AUDIT_QUERY_RUN: &str = "analytics.query.run";
/// Audit action: a `DELETE` ran on the analytics store.
pub const AUDIT_QUERY_DELETE_ROWS: &str = "analytics.query.delete_rows";
/// Audit action: stored log events were exported to a file.
pub const AUDIT_LOGS_EXPORT: &str = "analytics.logs.export";
/// Audit action: a query was saved.
pub const AUDIT_SAVED_CREATE: &str = "analytics.saved_query.create";
/// Audit action: a saved query was renamed or changed.
pub const AUDIT_SAVED_UPDATE: &str = "analytics.saved_query.update";
/// Audit action: a saved query was deleted.
pub const AUDIT_SAVED_DELETE: &str = "analytics.saved_query.delete";

/// Why a request on saved queries failed.
#[derive(Debug, thiserror::Error)]
pub enum SavedQueryError {
    #[error("saved query not found")]
    NotFound,
    #[error("there is already a saved query named `{0}`")]
    NameTaken(String),
    #[error("at most {MAX_QUERIES} saved queries; delete one first")]
    Limit,
    #[error("{0}")]
    Invalid(String),
    #[error(transparent)]
    Store(DomainError),
}

impl From<DomainError> for SavedQueryError {
    fn from(e: DomainError) -> Self {
        match e {
            DomainError::Invalid(m) => Self::Invalid(m),
            e => Self::Store(e),
        }
    }
}

/// The analytics console: storage figures, statements and saved queries.
#[derive(Debug)]
pub struct AnalyticsQueries {
    pub sql: Arc<dyn AnalyticsSql>,
    pub saved: Arc<dyn AnalyticsQueryRepository>,
    pub clock: Arc<dyn Clock>,
}

impl AnalyticsQueries {
    /// What the store holds.
    pub async fn storage(&self) -> Result<StorageStats, AnalyticsError> {
        self.sql.storage().await
    }

    /// The stored log events per service, the largest first.
    pub async fn log_services(&self) -> Result<Vec<ServiceLogs>, AnalyticsError> {
        self.sql.log_services().await
    }

    /// Runs one statement; `limit` is clamped to 1 to [`MAX_ROWS`]. A
    /// `DELETE` only counts its rows unless `confirm`.
    pub async fn run(&self, sql: &str, limit: Option<u32>, confirm: bool) -> Result<SqlOutcome, AnalyticsError> {
        validate_sql(sql).map_err(|e| AnalyticsError::Invalid(e.to_string()))?;

        let limit = limit.unwrap_or(DEFAULT_ROWS).clamp(1, MAX_ROWS);

        // The worker fills in the limits it runs searches with.
        let q = SqlRequest { sql: sql.to_owned(), limit, confirm, limits: SearchLimits::default() };

        self.sql.run(&q).await
    }

    /// Starts writing the stored log events of `scope` as a file.
    pub async fn export_logs(
        &self,
        scope: ExportScope,
        format: ExportFormat,
    ) -> Result<Box<dyn ExportChunks>, AnalyticsError> {
        // The worker fills in the limits, as for `run`.
        let q = LogExport { scope, format, limits: SearchLimits::default(), min_free_bytes: 0 };

        self.sql.export_logs(&q).await
    }

    /// Every saved query by name.
    pub async fn list(&self) -> Result<Vec<AnalyticsQuery>, SavedQueryError> {
        Ok(self.saved.list_queries().await?)
    }

    /// Saves a query under a new name.
    pub async fn create(&self, name: &str, sql: &str) -> Result<AnalyticsQuery, SavedQueryError> {
        let name = validate_query_name(name)?;
        validate_sql(sql)?;
        let now = self.clock.now();
        let q =
            AnalyticsQuery { id: AnalyticsQueryId::new(), name, sql: sql.to_owned(), created_at: now, updated_at: now };

        match self.saved.create_query(&q, MAX_QUERIES).await? {
            QueryCreated::Created => Ok(q),
            QueryCreated::NameTaken => Err(SavedQueryError::NameTaken(q.name)),
            QueryCreated::Full => Err(SavedQueryError::Limit),
        }
    }

    /// Replaces the name and SQL of a saved query.
    pub async fn update(&self, id: AnalyticsQueryId, name: &str, sql: &str) -> Result<AnalyticsQuery, SavedQueryError> {
        let name = validate_query_name(name)?;
        validate_sql(sql)?;
        let current = self.saved.get_query(id).await?.ok_or(SavedQueryError::NotFound)?;
        let q = AnalyticsQuery { name, sql: sql.to_owned(), updated_at: self.clock.now(), ..current };

        match self.saved.update_query(&q).await {
            Ok(true) => Ok(q),
            Ok(false) => Err(SavedQueryError::NotFound),
            Err(DomainError::Conflict(_)) => Err(SavedQueryError::NameTaken(q.name)),
            Err(e) => Err(e.into()),
        }
    }

    /// Deletes a saved query and returns it; `None` if there was none.
    pub async fn delete(&self, id: AnalyticsQueryId) -> Result<Option<AnalyticsQuery>, SavedQueryError> {
        let q = self.saved.get_query(id).await?;

        Ok(if self.saved.delete_query(id).await? { q } else { None })
    }
}
