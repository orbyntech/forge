//! Terminals and the commands run in them (D-325).

use async_trait::async_trait;
use forge_core::activity::NamedRef;
use forge_core::command_log::*;
use forge_core::{DomainError, DomainResult, Timestamp};
use sqlx::any::AnyRow;

use crate::row::*;
use crate::{Store, db_err};

const SESSION: &str = "s.id AS sid, s.workspace_id, s.user_id, s.person, s.kind, s.client, s.server_id, s.server_name,
    s.login, s.container, s.service_id, s.service_name, s.environments, s.recorded, s.started_at, s.ended_at,
    s.source_ip, s.login_grant, s.sent, s.sent_length, s.sent_sha256, s.sent_truncated, s.tty,
    s.reason, s.exit_status, s.bytes_in, s.bytes_out, s.stdin_sha256, s.approval_id";

/// A count that came from a `u64`, or 0 for a row from before migration 0030.
fn count(r: &AnyRow, col: &str) -> DomainResult<u64> {
    Ok(opt_int(r, col)?.and_then(|n| u64::try_from(n).ok()).unwrap_or(0))
}

/// `n` as SQL keeps it.
fn as_int(n: u64) -> i64 {
    i64::try_from(n).unwrap_or(i64::MAX)
}

fn sent(r: &AnyRow) -> DomainResult<Option<SentCommand>> {
    let Some(command) = opt_text(r, "sent")? else { return Ok(None) };

    Ok(Some(SentCommand {
        text: command,
        length: count(r, "sent_length")?,
        sha256: text(r, "sent_sha256")?,
        truncated: count(r, "sent_truncated")? != 0,
        tty: count(r, "tty")? != 0,
    }))
}

fn outcome(r: &AnyRow) -> DomainResult<Option<Outcome>> {
    let Some(reason) = opt_text(r, "reason")? else { return Ok(None) };

    Ok(Some(Outcome {
        reason,
        exit_status: opt_int(r, "exit_status")?.and_then(|n| u32::try_from(n).ok()),
        bytes_in: count(r, "bytes_in")?,
        bytes_out: count(r, "bytes_out")?,
        stdin_sha256: opt_text(r, "stdin_sha256")?,
    }))
}

fn session(r: &AnyRow) -> DomainResult<TerminalSession> {
    let service = match (opt_text(r, "service_id")?, opt_text(r, "service_name")?) {
        (Some(id), Some(name)) => Some(NamedRef { id, name }),
        _ => None,
    };

    Ok(TerminalSession {
        id: text(r, "sid")?,
        workspace_id: parsed(r, "workspace_id")?,
        user_id: parsed(r, "user_id")?,
        person: text(r, "person")?,
        kind: enum_col(r, "kind", SessionKind::parse)?,
        client: text(r, "client")?,
        node: NamedRef { id: text(r, "server_id")?, name: text(r, "server_name")? },
        login: text(r, "login")?,
        container: opt_text(r, "container")?,
        service,
        environments: serde_json::from_value(json(r, "environments")?).map_err(DomainError::internal)?,
        recorded: flag(r, "recorded")?,
        source_ip: opt_text(r, "source_ip")?,
        login_grant: opt_parsed(r, "login_grant")?,
        approval: opt_parsed(r, "approval_id")?,
        sent: sent(r)?,
        started_at: ts(r, "started_at")?,
        ended_at: opt_ts(r, "ended_at")?,
        outcome: outcome(r)?,
    })
}

fn command(r: &AnyRow) -> DomainResult<CommandRow> {
    let command = TerminalCommand {
        id: text(r, "cid")?,
        session_id: text(r, "sid")?,
        at: ts(r, "at")?,
        command: text(r, "command")?,
        directory: text(r, "directory")?,
        account: text(r, "account")?,
        typed: flag(r, "typed")?,
        truncated: flag(r, "truncated")?,
        skipped: u32_col(r, "skipped")?,
    };

    Ok(CommandRow { command, session: session(r)? })
}

/// `x` as text to find with `LIKE … ESCAPE '\'`.
fn contains(x: &str) -> String {
    format!("%{}%", x.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"))
}

/// The conditions of a filter and their values, for a table whose time and
/// id are `time` and `id`.
fn conditions(f: &CommandLogFilter, time: &str, id: &str) -> (String, Vec<String>, [i64; 3]) {
    let mut sql = format!("{time} >= $1 AND {time} < $2");
    let mut values = Vec::new();
    let mut and = |cond: &str, v: String| {
        values.push(v);
        sql.push_str(" AND ");
        sql.push_str(&cond.replace('?', &format!("${}", values.len() + 3)));
    };

    if let Some(w) = f.workspace {
        and("s.workspace_id = ?", w.to_string());
    }

    if let Some(u) = f.user {
        and("s.user_id = ?", u.to_string());
    }

    if let Some(n) = f.server {
        and("s.server_id = ?", n.to_string());
    }

    if let Some(x) = &f.session {
        and("s.id = ?", x.clone());
    }

    if let Some(k) = f.kind {
        and("s.kind = ?", k.as_str().to_owned());
    }

    if let Some(e) = &f.environment {
        and("s.environments LIKE ? ESCAPE '\\'", contains(&format!("\"{e}\"")));
    }

    // $3 is always used, so that its number stays the same.
    let (at, last) = f.before.clone().unwrap_or((Timestamp(i64::MAX), String::new()));
    and(&format!("({time} < $3 OR ({time} = $3 AND {id} < ?))"), last);
    let times = [f.since.map_or(0, |t| t.0), f.until.map_or(i64::MAX, |t| t.0), at.0];

    (sql, values, times)
}

#[async_trait]
impl CommandLogRepository for Store {
    async fn add_session(&self, s: &TerminalSession) -> DomainResult<()> {
        sqlx::query(
            "INSERT INTO terminal_sessions (id, workspace_id, user_id, person, kind, client, server_id, server_name,
             login, container, service_id, service_name, environments, recorded, started_at, ended_at,
             source_ip, login_grant, sent, sent_length, sent_sha256, sent_truncated, tty, approval_id)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16,
             $17, $18, $19, $20, $21, $22, $23, $24)",
        )
        .bind(&s.id)
        .bind(s.workspace_id.to_string())
        .bind(s.user_id.to_string())
        .bind(&s.person)
        .bind(s.kind.as_str())
        .bind(&s.client)
        .bind(&s.node.id)
        .bind(&s.node.name)
        .bind(&s.login)
        .bind(s.container.clone())
        .bind(s.service.as_ref().map(|x| x.id.clone()))
        .bind(s.service.as_ref().map(|x| x.name.clone()))
        .bind(serde_json::to_string(&s.environments).map_err(DomainError::internal)?)
        .bind(b(s.recorded))
        .bind(s.started_at.0)
        .bind(s.ended_at.map(|t| t.0))
        .bind(s.source_ip.clone())
        .bind(s.login_grant.map(|g| g.to_string()))
        .bind(s.sent.as_ref().map(|c| c.text.clone()))
        .bind(s.sent.as_ref().map(|c| as_int(c.length)))
        .bind(s.sent.as_ref().map(|c| c.sha256.clone()))
        .bind(s.sent.as_ref().map(|c| b(c.truncated)))
        .bind(s.sent.as_ref().map(|c| b(c.tty)))
        .bind(s.approval.map(|a| a.to_string()))
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn set_session_place(&self, s: &TerminalSession) -> DomainResult<()> {
        sqlx::query(
            "UPDATE terminal_sessions SET container = $2, service_id = $3, service_name = $4, environments = $5
             WHERE id = $1",
        )
        .bind(&s.id)
        .bind(s.container.clone())
        .bind(s.service.as_ref().map(|x| x.id.clone()))
        .bind(s.service.as_ref().map(|x| x.name.clone()))
        .bind(serde_json::to_string(&s.environments).map_err(DomainError::internal)?)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn end_session(&self, id: &str, at: Timestamp, how: &Outcome) -> DomainResult<()> {
        sqlx::query(
            "UPDATE terminal_sessions SET ended_at = $2, reason = $3, exit_status = $4, bytes_in = $5,
             bytes_out = $6, stdin_sha256 = $7 WHERE id = $1 AND ended_at IS NULL",
        )
        .bind(id)
        .bind(at.0)
        .bind(&how.reason)
        .bind(how.exit_status.map(i64::from))
        .bind(as_int(how.bytes_in))
        .bind(as_int(how.bytes_out))
        .bind(how.stdin_sha256.clone())
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(())
    }

    async fn end_sessions_before(&self, at: Timestamp) -> DomainResult<u64> {
        let done = sqlx::query(
            "UPDATE terminal_sessions SET ended_at = $1, reason = $2 WHERE ended_at IS NULL AND started_at < $1",
        )
        .bind(at.0)
        .bind(SERVER_RESTARTED)
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected())
    }

    async fn get_session(&self, id: &str) -> DomainResult<Option<TerminalSession>> {
        let r = sqlx::query(&format!("SELECT {SESSION} FROM terminal_sessions s WHERE s.id = $1"))
            .bind(id)
            .fetch_optional(self.pool())
            .await
            .map_err(db_err)?;

        r.as_ref().map(session).transpose()
    }

    async fn sessions(&self, f: &CommandLogFilter, limit: u32) -> DomainResult<Vec<TerminalSession>> {
        let (mut cond, mut values, times) = conditions(f, "s.started_at", "s.id");

        if let Some(t) = f.text.as_deref().filter(|t| !t.is_empty()) {
            values.push(contains(&t.to_lowercase()));
            cond.push_str(&format!(" AND LOWER(s.sent) LIKE ${} ESCAPE '\\'", values.len() + 3));
        }

        if f.failed {
            cond.push_str(" AND s.sent IS NOT NULL AND s.ended_at IS NOT NULL AND COALESCE(s.exit_status, -1) <> 0");
        }

        // One that ended without showing anything cannot be watched.
        if f.recording {
            cond.push_str(
                " AND EXISTS (SELECT 1 FROM terminal_recordings r WHERE r.session = s.id
                  AND (r.ended_at IS NULL OR r.bytes > 0 OR r.cut IS NOT NULL))",
            );
        }

        let sql = format!(
            "SELECT {SESSION} FROM terminal_sessions s WHERE {cond} ORDER BY s.started_at DESC, s.id DESC LIMIT {}",
            limit.clamp(1, MAX_PAGE)
        );
        let mut q = sqlx::query(&sql);

        for t in times {
            q = q.bind(t);
        }

        for v in values {
            q = q.bind(v);
        }

        q.fetch_all(self.pool()).await.map_err(db_err)?.iter().map(session).collect()
    }

    async fn add_command(&self, c: &TerminalCommand) -> DomainResult<bool> {
        let done = sqlx::query(
            "INSERT INTO terminal_commands (id, session_id, at, command, directory, account, typed, truncated, skipped)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9) ON CONFLICT (id) DO NOTHING",
        )
        .bind(&c.id)
        .bind(&c.session_id)
        .bind(c.at.0)
        .bind(&c.command)
        .bind(&c.directory)
        .bind(&c.account)
        .bind(b(c.typed))
        .bind(b(c.truncated))
        .bind(i64::from(c.skipped))
        .execute(self.pool())
        .await
        .map_err(db_err)?;

        Ok(done.rows_affected() > 0)
    }

    async fn commands(&self, f: &CommandLogFilter, limit: u32) -> DomainResult<Vec<CommandRow>> {
        let (mut cond, mut values, times) = conditions(f, "c.at", "c.id");

        if let Some(t) = f.text.as_deref().filter(|t| !t.is_empty()) {
            values.push(contains(&t.to_lowercase()));
            cond.push_str(&format!(" AND LOWER(c.command) LIKE ${} ESCAPE '\\'", values.len() + 3));
        }

        if f.typed {
            cond.push_str(" AND c.typed = 1");
        }

        let sql = format!(
            "SELECT c.id AS cid, c.at, c.command, c.directory, c.account, c.typed, c.truncated, c.skipped, {SESSION}
             FROM terminal_commands c JOIN terminal_sessions s ON s.id = c.session_id
             WHERE {cond} ORDER BY c.at DESC, c.id DESC LIMIT {}",
            limit.clamp(1, MAX_PAGE)
        );
        let mut q = sqlx::query(&sql);

        for t in times {
            q = q.bind(t);
        }

        for v in values {
            q = q.bind(v);
        }

        q.fetch_all(self.pool()).await.map_err(db_err)?.iter().map(command).collect()
    }

    async fn sweep_commands(&self, before: Timestamp) -> DomainResult<u64> {
        let mut tx = self.pool().begin().await.map_err(db_err)?;
        let commands = sqlx::query("DELETE FROM terminal_commands WHERE at < $1")
            .bind(before.0)
            .execute(&mut *tx)
            .await
            .map_err(db_err)?;
        let sessions = sqlx::query(
            "DELETE FROM terminal_sessions WHERE ended_at < $1
             AND NOT EXISTS (SELECT 1 FROM terminal_commands c WHERE c.session_id = terminal_sessions.id)",
        )
        .bind(before.0)
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
        tx.commit().await.map_err(db_err)?;

        Ok(commands.rows_affected() + sessions.rows_affected())
    }
}
