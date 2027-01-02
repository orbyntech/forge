//! What is known about recordings of terminals (D-337); their content is
//! files.

use async_trait::async_trait;
use forge_core::terminal_recordings::{RecordingCut, RecordingRepository, TerminalRecording};
use forge_core::{DomainError, DomainResult, Timestamp};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

/// Sessions asked for in one statement.
const BATCH: usize = 200;

fn recording(r: &AnyRow) -> DomainResult<TerminalRecording> {
    let cut = opt_text(r, "cut")?.map(|c| {
        RecordingCut::parse(&c).ok_or_else(|| DomainError::Internal(format!("unknown end of a recording `{c}`")))
    });

    Ok(TerminalRecording {
        session: text(r, "session")?,
        workspace_id: parsed(r, "workspace_id")?,
        server_id: parsed(r, "server_id")?,
        started_at: ts(r, "started_at")?,
        ended_at: opt_ts(r, "ended_at")?,
        bytes: u64::from(u32_col(r, "bytes")?),
        parts: u32_col(r, "parts")?,
        cut: cut.transpose()?,
        expires_at: ts(r, "expires_at")?,
    })
}

#[async_trait]
impl RecordingRepository for Store {
    async fn add_recording(&self, r: &TerminalRecording) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO terminal_recordings (session, workspace_id, server_id, started_at, bytes, parts, expires_at)
             VALUES ($1, $2, $3, $4, 0, 0, $5)",
        )
        .bind(&r.session)
        .bind(r.workspace_id.to_string())
        .bind(r.server_id.to_string())
        .bind(r.started_at.0)
        .bind(r.expires_at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn end_recording(
        &self,
        session: &str,
        at: Timestamp,
        (bytes, parts): (u64, u32),
        cut: Option<RecordingCut>,
    ) -> DomainResult<()> {
        sqlx::query(
            "UPDATE terminal_recordings SET ended_at = $1, bytes = $2, parts = $3, cut = $4 WHERE session = $5",
        )
        .bind(at.0)
        .bind(i64::try_from(bytes).map_err(DomainError::internal)?)
        .bind(i64::from(parts))
        .bind(cut.map(RecordingCut::as_str))
        .bind(session)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn recordings(&self, sessions: &[String]) -> DomainResult<Vec<TerminalRecording>> {
        let mut out = Vec::new();

        for some in sessions.chunks(BATCH) {
            let marks: Vec<String> = (1..=some.len()).map(|i| format!("${i}")).collect();
            let sql = format!("SELECT * FROM terminal_recordings WHERE session IN ({})", marks.join(", "));
            let mut query = sqlx::query(&sql);

            for s in some {
                query = query.bind(s);
            }

            let rows = query.fetch_all(self.pool()).await.map_err(db_err)?;

            for r in &rows {
                out.push(recording(r)?);
            }
        }

        Ok(out)
    }

    async fn end_open_recordings(&self, started: Timestamp) -> DomainResult<()> {
        sqlx::query(
            "UPDATE terminal_recordings SET ended_at = $1, cut = $2 WHERE ended_at IS NULL AND started_at < $1",
        )
        .bind(started.0)
        .bind(RecordingCut::ServerStopped.as_str())
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn expired_recordings(&self, now: Timestamp) -> DomainResult<Vec<String>> {
        let rows =
            sqlx::query("SELECT session FROM terminal_recordings WHERE expires_at <= $1 AND ended_at IS NOT NULL")
                .bind(now.0)
                .fetch_all(self.pool())
                .await
                .map_err(db_err)?;

        rows.iter().map(|r| text(r, "session")).collect()
    }

    async fn oldest_recordings(&self, limit: u32) -> DomainResult<Vec<TerminalRecording>> {
        let rows = sqlx::query(
            "SELECT * FROM terminal_recordings WHERE ended_at IS NOT NULL ORDER BY ended_at, session LIMIT $1",
        )
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(recording).collect()
    }

    async fn remove_recording(&self, session: &str) -> DomainResult<()> {
        sqlx::query("DELETE FROM terminal_recordings WHERE session = $1")
            .bind(session)
            .execute(self.pool())
            .await
            .map_err(db_err)?;

        Ok(())
    }
}
