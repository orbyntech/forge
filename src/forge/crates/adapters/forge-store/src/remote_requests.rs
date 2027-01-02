//! Requests for approval, decisions and break-glass (D-336).

use async_trait::async_trait;
use forge_core::remote_requests::*;
use forge_core::{DomainError, DomainResult, RemoteRequestId, Timestamp, UserId};
use sqlx::any::AnyRow;

use crate::remote_rules::write;
use crate::row::*;
use crate::{Store, db_err};

fn request(r: &AnyRow) -> DomainResult<RemoteRequest> {
    let minutes = opt_int(r, "minutes")?.map(|m| u32::try_from(m).map_err(DomainError::internal)).transpose()?;

    Ok(RemoteRequest {
        id: parsed(r, "id")?,
        workspace_id: parsed(r, "workspace_id")?,
        wanted: Wanted {
            requester: parsed(r, "requester_id")?,
            kind: enum_col(r, "kind", RequestKind::parse)?,
            server_id: opt_parsed(r, "server_id")?,
            account: text(r, "account")?,
            container: opt_text(r, "container")?,
            command_sha256: opt_text(r, "command_sha256")?,
            stdin_sha256: opt_text(r, "stdin_sha256")?,
            tty: flag(r, "tty")?,
            minutes,
            assignment: opt_parsed(r, "assignment_id")?,
        },
        fingerprint: text(r, "fingerprint")?,
        command: opt_text(r, "command")?,
        stdin_bytes: u64::from(u32_col(r, "stdin_bytes")?),
        reason: opt_text(r, "reason")?,
        needs: serde_json::from_value(json(r, "needs")?).map_err(DomainError::internal)?,
        status: enum_col(r, "status", RequestStatus::parse)?,
        created_at: ts(r, "created_at")?,
        expires_at: ts(r, "expires_at")?,
        settled_at: opt_ts(r, "settled_at")?,
        used_at: opt_ts(r, "used_at")?,
        session: opt_text(r, "session")?,
    })
}

fn decision(r: &AnyRow) -> DomainResult<Decision> {
    Ok(Decision {
        request: parsed(r, "request_id")?,
        approver: parsed(r, "approver_id")?,
        approve: flag(r, "approve")?,
        note: opt_text(r, "note")?,
        at: ts(r, "at")?,
    })
}

fn glass(r: &AnyRow) -> DomainResult<BreakGlass> {
    Ok(BreakGlass {
        session: text(r, "session")?,
        workspace_id: parsed(r, "workspace_id")?,
        server_id: parsed(r, "server_id")?,
        user_id: parsed(r, "user_id")?,
        account: text(r, "account")?,
        kind: enum_col(r, "kind", RequestKind::parse)?,
        command: opt_text(r, "command")?,
        reason: text(r, "reason")?,
        at: ts(r, "at")?,
        reviewed_by: opt_parsed(r, "reviewed_by")?,
        reviewed_at: opt_ts(r, "reviewed_at")?,
        note: opt_text(r, "note")?,
    })
}

#[async_trait]
impl RemoteRequestRepository for Store {
    async fn add_remote_request(&self, r: &RemoteRequest) -> DomainResult<()> {
        let w = &r.wanted;

        sqlx::query(
            "INSERT INTO remote_requests (id, workspace_id, requester_id, kind, server_id, account, container,
             command_sha256, stdin_sha256, stdin_bytes, tty, minutes, assignment_id, fingerprint, command, reason,
             needs, status, created_at, expires_at)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20)",
        )
        .bind(r.id.to_string())
        .bind(r.workspace_id.to_string())
        .bind(w.requester.to_string())
        .bind(w.kind.as_str())
        .bind(w.server_id.map(|s| s.to_string()))
        .bind(&w.account)
        .bind(w.container.clone())
        .bind(w.command_sha256.clone())
        .bind(w.stdin_sha256.clone())
        .bind(i64::try_from(r.stdin_bytes).map_err(DomainError::internal)?)
        .bind(b(w.tty))
        .bind(w.minutes.map(i64::from))
        .bind(w.assignment.map(|a| a.to_string()))
        .bind(&r.fingerprint)
        .bind(r.command.clone())
        .bind(r.reason.clone())
        .bind(write(&r.needs)?)
        .bind(r.status.as_str())
        .bind(r.created_at.0)
        .bind(r.expires_at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn get_remote_request(&self, id: RemoteRequestId) -> DomainResult<Option<RemoteRequest>> {
        let row = sqlx::query("SELECT * FROM remote_requests WHERE id = $1")
            .bind(id.to_string())
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        row.as_ref().map(request).transpose()
    }

    async fn live_remote_request(&self, fingerprint: &str, now: Timestamp) -> DomainResult<Option<RemoteRequest>> {
        let row = sqlx::query(
            "SELECT * FROM remote_requests
             WHERE fingerprint = $1 AND status IN ('pending', 'approved') AND expires_at > $2
             ORDER BY created_at DESC, id DESC LIMIT 1",
        )
        .bind(fingerprint)
        .bind(now.0)
        .fetch_optional(self.pool())
        .await
        .map_err(db_err)?;

        row.as_ref().map(request).transpose()
    }

    async fn remote_requests(&self, f: &RequestFilter) -> DomainResult<Vec<RemoteRequest>> {
        // An empty text means any: SQLite and PostgreSQL disagree on the
        // type of a bare NULL parameter.
        let rows = sqlx::query(
            "SELECT * FROM remote_requests
             WHERE ($1 = '' OR requester_id = $1) AND ($2 = '' OR status = $2)
             ORDER BY created_at DESC, id DESC LIMIT $3",
        )
        .bind(f.requester.map_or_else(String::new, |u| u.to_string()))
        .bind(f.status.map_or("", RequestStatus::as_str))
        .bind(i64::from(f.limit))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(request).collect()
    }

    async fn count_pending_requests(&self, requester: UserId, now: Timestamp) -> DomainResult<u32> {
        let row = sqlx::query(
            "SELECT COUNT(*) AS n FROM remote_requests
             WHERE requester_id = $1 AND status = 'pending' AND expires_at > $2",
        )
        .bind(requester.to_string())
        .bind(now.0)
        .fetch_one(self.pool())
        .await
        .map_err(db_err)?;

        u32_col(&row, "n")
    }

    async fn add_remote_decision(&self, d: &Decision) -> DomainResult<bool> {
        let done = sqlx::query(
            "INSERT INTO remote_decisions (request_id, approver_id, approve, note, at)
             SELECT id, $2, $3, $4, $5 FROM remote_requests WHERE id = $1 AND status = 'pending' AND expires_at > $5
             ON CONFLICT (request_id, approver_id) DO NOTHING",
        )
        .bind(d.request.to_string())
        .bind(d.approver.to_string())
        .bind(b(d.approve))
        .bind(d.note.clone())
        .bind(d.at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }

    async fn remote_decisions(&self, requests: &[RemoteRequestId]) -> DomainResult<Vec<Decision>> {
        if requests.is_empty() {
            return Ok(Vec::new());
        }

        let marks: Vec<String> = (1..=requests.len()).map(|i| format!("${i}")).collect();
        let sql = format!(
            "SELECT * FROM remote_decisions WHERE request_id IN ({}) ORDER BY at, approver_id",
            marks.join(", ")
        );
        let query = requests.iter().fold(sqlx::query(&sql), |q, id| q.bind(id.to_string()));
        let rows = query.fetch_all(self.pool()).await.map_err(db_err)?;

        rows.iter().map(decision).collect()
    }

    async fn settle_remote_request(
        &self,
        id: RemoteRequestId,
        status: RequestStatus,
        at: Timestamp,
        expires_at: Timestamp,
    ) -> DomainResult<bool> {
        let done = sqlx::query(
            "UPDATE remote_requests SET status = $2, settled_at = $3, expires_at = $4
             WHERE id = $1 AND status = 'pending' AND expires_at > $3",
        )
        .bind(id.to_string())
        .bind(status.as_str())
        .bind(at.0)
        .bind(expires_at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }

    async fn use_remote_request(&self, id: RemoteRequestId, session: &str, now: Timestamp) -> DomainResult<bool> {
        let done = sqlx::query(
            "UPDATE remote_requests SET status = 'used', used_at = $3, session = $2
             WHERE id = $1 AND status = 'approved' AND expires_at > $3",
        )
        .bind(id.to_string())
        .bind(session)
        .bind(now.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }

    async fn expire_remote_requests(&self, now: Timestamp) -> DomainResult<Vec<RemoteRequest>> {
        let rows = sqlx::query(
            "UPDATE remote_requests SET status = 'expired', settled_at = $1
             WHERE status IN ('pending', 'approved') AND expires_at <= $1 RETURNING *",
        )
        .bind(now.0)
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(request).collect()
    }

    async fn add_break_glass(&self, g: &BreakGlass) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO break_glass_reviews (session, workspace_id, server_id, user_id, account, kind, command,
             reason, at) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(&g.session)
        .bind(g.workspace_id.to_string())
        .bind(g.server_id.to_string())
        .bind(g.user_id.to_string())
        .bind(&g.account)
        .bind(g.kind.as_str())
        .bind(g.command.clone())
        .bind(&g.reason)
        .bind(g.at.0)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn get_break_glass(&self, session: &str) -> DomainResult<Option<BreakGlass>> {
        let row = sqlx::query("SELECT * FROM break_glass_reviews WHERE session = $1")
            .bind(session)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        row.as_ref().map(glass).transpose()
    }

    async fn break_glass(&self, open: bool, limit: u32) -> DomainResult<Vec<BreakGlass>> {
        let rows = sqlx::query(
            "SELECT * FROM break_glass_reviews WHERE ($1 = 0 OR reviewed_at IS NULL)
             ORDER BY at DESC, session LIMIT $2",
        )
        .bind(b(open))
        .bind(i64::from(limit))
        .fetch_all(self.pool())
        .await
        .map_err(db_err)?;

        rows.iter().map(glass).collect()
    }

    async fn review_break_glass(&self, session: &str, by: UserId, note: &str, at: Timestamp) -> DomainResult<bool> {
        let done = sqlx::query(
            "UPDATE break_glass_reviews SET reviewed_by = $2, reviewed_at = $3, note = $4
             WHERE session = $1 AND reviewed_at IS NULL",
        )
        .bind(session)
        .bind(by.to_string())
        .bind(at.0)
        .bind(note)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }
}
