//! A log export read from the worker, one frame at a time (D-297).

use std::time::Duration;

use async_trait::async_trait;
use forge_analytics_proto::{EXPORT_LIMITS, Reply, Request, Response, read_message, write_message};
use forge_core::analytics::AnalyticsError;
use forge_core::analytics_sql::{ExportChunks, LogExport};
use tokio::sync::OwnedSemaphorePermit;

use super::client::{CallError, Conn, WorkerClient};

/// Longest wait for the next bytes; the engine may have to search days
/// without a matching event first.
const CHUNK_WAIT: Duration = Duration::from_secs(300);

/// A running export. Dropping it closes the connection, which stops the
/// worker's side.
pub(super) struct WorkerExport {
    /// `None` once the export ended.
    conn: Option<Conn>,
    /// Read ahead by [`Self::start`].
    first: Option<Vec<u8>>,
    _slot: OwnedSemaphorePermit,
}

impl std::fmt::Debug for WorkerExport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WorkerExport").field("running", &self.conn.is_some()).finish_non_exhaustive()
    }
}

impl WorkerExport {
    /// Starts the export and waits for its first bytes, so a refusal is
    /// known before the download begins.
    pub(super) async fn start(client: &WorkerClient, q: &LogExport) -> Result<Self, CallError> {
        let (mut conn, slot) = client.dedicated().await?;
        write_message(&mut conn, &Request::ExportLogs(q.clone()), &[]).await.map_err(|_| CallError::Down)?;
        let mut export = Self { conn: Some(conn), first: None, _slot: slot };
        export.first = export.read().await?;

        Ok(export)
    }

    async fn read(&mut self) -> Result<Option<Vec<u8>>, CallError> {
        // Taken out while reading: after an error or the end there is
        // nothing more to read.
        let Some(mut conn) = self.conn.take() else { return Ok(None) };
        let (reply, blob): (Response, Vec<u8>) =
            tokio::time::timeout(CHUNK_WAIT, read_message(&mut conn, EXPORT_LIMITS))
                .await
                .map_err(|_| CallError::Timeout)?
                .map_err(|_| CallError::Down)?;

        match reply? {
            Reply::ExportChunk => {
                self.conn = Some(conn);
                Ok(Some(blob))
            }
            Reply::ExportEnd => Ok(None),
            _ => Err(CallError::Unexpected),
        }
    }
}

#[async_trait]
impl ExportChunks for WorkerExport {
    async fn next_chunk(&mut self) -> Result<Option<Vec<u8>>, AnalyticsError> {
        if let Some(first) = self.first.take() {
            return Ok(Some(first));
        }

        Ok(self.read().await?)
    }
}
