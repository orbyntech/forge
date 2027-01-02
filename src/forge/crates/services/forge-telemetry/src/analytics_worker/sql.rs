//! Administrators' SQL through the worker's control socket (D-297).

use std::time::Duration;

use async_trait::async_trait;
use forge_analytics_proto::{Reply, Request};
use forge_core::analytics::AnalyticsError;
use forge_core::analytics_sql::{
    AnalyticsSql, DELETE_TIMEOUT_SECS, ExportChunks, LogExport, ServiceLogs, SqlOutcome, SqlRequest, StorageStats,
};

use super::client::{CallError, READ_WAIT, SEARCH_MARGIN, WorkerClient};
use super::export::WorkerExport;

#[async_trait]
impl AnalyticsSql for WorkerClient {
    async fn storage(&self) -> Result<StorageStats, AnalyticsError> {
        match self.call(&Request::Storage, &[], READ_WAIT).await? {
            Reply::Storage(s) => Ok(s),
            _ => Err(CallError::Unexpected.into()),
        }
    }

    async fn log_services(&self) -> Result<Vec<ServiceLogs>, AnalyticsError> {
        match self.call(&Request::LogServices, &[], READ_WAIT).await? {
            Reply::LogServices(s) => Ok(s),
            _ => Err(CallError::Unexpected.into()),
        }
    }

    async fn run(&self, q: &SqlRequest) -> Result<SqlOutcome, AnalyticsError> {
        // A confirmed delete counts first, then deletes.
        let delete = if q.confirm {
            Duration::from_secs(u64::from(DELETE_TIMEOUT_SECS)) + SEARCH_MARGIN
        } else {
            Duration::ZERO
        };

        match self.call(&Request::RunSql(q.clone()), &[], self.search_wait() + delete).await? {
            Reply::Sql(o) => Ok(o),
            _ => Err(CallError::Unexpected.into()),
        }
    }

    async fn export_logs(&self, q: &LogExport) -> Result<Box<dyn ExportChunks>, AnalyticsError> {
        Ok(Box::new(WorkerExport::start(self, q).await?))
    }
}
