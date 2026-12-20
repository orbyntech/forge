//! A person's own sessions: when and from where each was last used, and
//! signing one out by an id that is neither its token nor its stored hash
//! (`GET /api/v1/me/sessions`).

use std::sync::Arc;
use std::time::Duration;

use forge_core::model::{Session, SessionActivity, SessionKind};
use forge_core::ports::SessionRepository;
use forge_core::{Clock, DomainResult, Timestamp, UserId};
use forge_secrets::crypto::sha256_hex;
use serde::Serialize;

use crate::once_per_window::OncePerWindow;

/// A session's last use is written at most once per this window.
const TOUCH_WINDOW: Duration = Duration::from_secs(60);
/// Longest user agent kept, in characters.
const MAX_USER_AGENT: usize = 256;
/// Hex characters in a public session id (96 bits).
const PUBLIC_ID_LEN: usize = 24;

/// The id a session is shown and signed out by: a hash of its stored hash
/// under a separate label, so it reveals neither the token nor the row key.
#[must_use]
pub fn public_id(id_hash: &str) -> String {
    let mut id = sha256_hex(format!("forge-session-id:{id_hash}").as_bytes());
    id.truncate(PUBLIC_ID_LEN);

    id
}

/// One of the caller's sessions, as the session list shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SessionView {
    /// The public id ([`public_id`]); never the token.
    pub id: String,
    /// `web` (the console) or `bearer` (the CLI and other clients).
    pub kind: SessionKind,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    /// Last authenticated request, to within a minute; `None` before the first.
    pub last_seen: Option<Timestamp>,
    pub user_agent: Option<String>,
    /// Client address of the last request.
    pub ip: Option<String>,
    /// The session this request was made with.
    pub current: bool,
}

/// A session that was signed out, with the row key the caller needs to
/// end the connections opened with it.
#[derive(Debug, Clone)]
pub struct RevokedSession {
    pub view: SessionView,
    pub id_hash: String,
}

/// Records session use and lists and signs out a person's sessions.
#[derive(Debug)]
pub struct SessionActivityLog {
    sessions: Arc<dyn SessionRepository>,
    clock: Arc<dyn Clock>,
    touched: OncePerWindow,
}

impl SessionActivityLog {
    /// Creates the log over the session store.
    #[must_use]
    pub fn new(sessions: Arc<dyn SessionRepository>, clock: Arc<dyn Clock>) -> Self {
        Self { sessions, clock, touched: OncePerWindow::new(TOUCH_WINDOW) }
    }

    /// Records that `session` made a request, at most once a minute per
    /// session. Connector sessions are not shown, so they are not recorded.
    /// A failed write is logged: activity is advisory and must not fail
    /// the request.
    pub async fn touch(&self, session: &Session, user_agent: Option<&str>, ip: Option<String>) {
        let now = self.clock.now();

        if session.connection_id.is_some() || !self.touched.first(&session.id_hash, now) {
            return;
        }

        let activity = SessionActivity {
            last_seen: Some(now),
            user_agent: user_agent.map(|ua| ua.chars().filter(|c| !c.is_control()).take(MAX_USER_AGENT).collect()),
            ip,
        };

        if let Err(e) = self.sessions.touch_session(&session.id_hash, session.user_id, &activity).await {
            tracing::warn!(error = %e, "could not record session activity");
        }
    }

    /// The user's unexpired sessions, newest first, without connector
    /// sessions. `current` is the stored hash of the request's session.
    pub async fn list(&self, user: UserId, current: Option<&str>) -> DomainResult<Vec<SessionView>> {
        let now = self.clock.now();
        let rows = self.sessions.list_user_sessions(user).await?;

        Ok(rows
            .into_iter()
            .filter(|(s, _)| s.connection_id.is_none() && s.expires_at > now)
            .map(|(s, a)| view(&s, a, current))
            .collect())
    }

    /// Signs out the user's session with public id `id`; `None` when the
    /// user has no such session. Only the user's own sessions are matched.
    pub async fn revoke(&self, user: UserId, id: &str, current: Option<&str>) -> DomainResult<Option<RevokedSession>> {
        let rows = self.sessions.list_user_sessions(user).await?;
        let found = rows.into_iter().find(|(s, _)| s.connection_id.is_none() && public_id(&s.id_hash) == id);

        let Some((session, activity)) = found else {
            return Ok(None);
        };

        self.sessions.delete_session(&session.id_hash).await?;
        self.touched.forget(&session.id_hash);

        Ok(Some(RevokedSession { view: view(&session, activity, current), id_hash: session.id_hash }))
    }
}

fn view(s: &Session, a: SessionActivity, current: Option<&str>) -> SessionView {
    SessionView {
        id: public_id(&s.id_hash),
        kind: s.kind,
        created_at: s.created_at,
        expires_at: s.expires_at,
        last_seen: a.last_seen,
        user_agent: a.user_agent,
        ip: a.ip,
        current: current.is_some_and(|c| c == s.id_hash),
    }
}
