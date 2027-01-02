//! The command log (D-325): terminals opened through Forge and the commands
//! run in them.
//!
//! * `GET /api/v1/command-log/sessions`
//! * `GET /api/v1/command-log/commands`
//! * `POST /api/v1/command-log/preview`: what an alert rule would have matched.
//!
//! Reading it needs `remote.history` on the workspace. Everyone may read their own terminals (`mine=true`).

use std::collections::HashMap;

use axum::Json;
use axum::extract::{Query, State};
use forge_alerts::terminal::{TERMINAL_COMMAND, TerminalRule, matching};
use forge_core::command_log::{CommandLogFilter, CommandRow, MAX_PAGE, SessionKind, TerminalSession};
use forge_core::terminal_recordings::{RecordingCut, TerminalRecording};
use forge_core::{Action, EntityRef, ServerId, Timestamp, UserId, WorkspaceId};
use serde::{Deserialize, Serialize};

use crate::api::areas::RemoteState;
use crate::auth::{Caller, Ws};
use crate::error::{ApiError, ApiResult};

const DEFAULT_PAGE: u32 = 100;
/// The latest commands a rule is tried on, and the examples returned.
const PREVIEW_PAGES: u32 = 10;
const PREVIEW_EXAMPLES: usize = 10;

#[derive(Debug, Deserialize, schemars::JsonSchema)]
pub struct LogQuery {
    /// The workspace (default: this deployment's workspace).
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace: Option<WorkspaceId>,
    /// Only your own terminals; needs no role.
    #[serde(default)]
    pub mine: bool,
    /// Only this person's terminals: an id, user name or email.
    #[serde(default)]
    pub user: Option<String>,
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub server: Option<ServerId>,
    /// One terminal session.
    #[serde(default)]
    pub session: Option<String>,
    /// An environment's id.
    #[serde(default)]
    pub environment: Option<String>,
    /// `terminal`, `container` or `exec`.
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub kind: Option<SessionKind>,
    /// Text in the command; for sessions, in the command sent.
    #[serde(default)]
    pub q: Option<String>,
    /// Only commands sent that did not end with exit status 0, or whose
    /// result is not known (sessions only).
    #[serde(default)]
    pub failed: bool,
    /// Only those with a recording, or kept output, that can be watched
    /// (sessions only).
    #[serde(default)]
    pub recording: bool,
    /// Also commands that other commands started (commands only).
    #[serde(default)]
    pub started: bool,
    /// Not before this time (epoch ms).
    #[serde(default)]
    pub since: Option<i64>,
    /// Before this time (epoch ms).
    #[serde(default)]
    pub until: Option<i64>,
    /// The `next` of the page before.
    #[serde(default)]
    pub before: Option<String>,
    /// 1 to 500, default 100.
    #[serde(default)]
    pub limit: Option<u32>,
}

/// One page, newest first.
#[derive(Debug, Serialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    /// Pass it as `before` for older entries; absent on the last page.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub next: Option<String>,
}

/// A session, and what is known about its recording (D-337).
#[derive(Debug, Serialize)]
pub struct SessionRow {
    #[serde(flatten)]
    pub session: TerminalSession,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recording: Option<RecordingInfo>,
}

#[derive(Debug, Serialize)]
pub struct RecordingInfo {
    /// Output recorded; 0 while the session runs.
    pub bytes: u64,
    /// Why it does not hold everything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut: Option<RecordingCut>,
    pub expires_at: Timestamp,
}

impl From<TerminalRecording> for RecordingInfo {
    fn from(r: TerminalRecording) -> Self {
        Self { bytes: r.bytes, cut: r.cut, expires_at: r.expires_at }
    }
}

/// `<epoch ms>:<id>`.
fn cursor(s: &str) -> ApiResult<(Timestamp, String)> {
    s.split_once(':')
        .and_then(|(at, id)| Some((Timestamp(at.parse().ok()?), id.to_owned())))
        .ok_or_else(|| ApiError::bad_request("`before` is not the `next` of a page"))
}

async fn filter(
    state: &RemoteState,
    caller: &Caller,
    default: WorkspaceId,
    q: LogQuery,
) -> ApiResult<(CommandLogFilter, u32)> {
    let ws = q.workspace.unwrap_or(default);
    let me = caller.session.user.id;

    // By id also for somebody who was deleted since.
    let mut user = if q.mine { Some(me) } else { q.user.as_deref().and_then(|u| u.trim().parse::<UserId>().ok()) };

    if user != Some(me) {
        caller.authorize(Action::RemoteHistory, EntityRef::workspace(ws)).await?;
    }

    if let (None, Some(name)) = (user, &q.user) {
        user = Some(state.directory.find_user(name).await?);
    }

    let limit = q.limit.unwrap_or(DEFAULT_PAGE).clamp(1, MAX_PAGE);
    let f = CommandLogFilter {
        workspace: Some(ws),
        user,
        server: q.server,
        session: q.session,
        environment: q.environment,
        kind: q.kind,
        text: q.q,
        failed: q.failed,
        recording: q.recording,
        typed: !q.started,
        since: q.since.map(Timestamp),
        until: q.until.map(Timestamp),
        before: q.before.as_deref().map(cursor).transpose()?,
    };

    Ok((f, limit))
}

fn page<T>(items: Vec<T>, limit: u32, key: impl Fn(&T) -> (Timestamp, &str)) -> Page<T> {
    let full = items.len() >= limit as usize;
    let next = items.last().filter(|_| full).map(|x| {
        let (at, id) = key(x);

        format!("{}:{id}", at.0)
    });

    Page { items, next }
}

/// `GET /command-log/sessions`.
pub async fn sessions(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<LogQuery>,
) -> ApiResult<Json<Page<SessionRow>>> {
    let (f, limit) = filter(&state, &caller, default, q).await?;
    let sessions = state.command_log.sessions(&f, limit).await?;
    let ids: Vec<String> = sessions.iter().map(|s| s.id.clone()).collect();
    let mut taped: HashMap<String, TerminalRecording> =
        state.command_log.recordings.of(&ids).await?.into_iter().map(|r| (r.session.clone(), r)).collect();
    let items = sessions
        .into_iter()
        .map(|session| SessionRow { recording: taped.remove(&session.id).map(Into::into), session })
        .collect();

    Ok(Json(page(items, limit, |s: &SessionRow| (s.session.started_at, &s.session.id))))
}

/// `GET /command-log/commands`.
pub async fn commands(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(default): Ws,
    Query(q): Query<LogQuery>,
) -> ApiResult<Json<Page<CommandRow>>> {
    let (f, limit) = filter(&state, &caller, default, q).await?;
    let items = state.command_log.commands(&f, limit).await?;

    Ok(Json(page(items, limit, |c| (c.command.at, &c.command.id))))
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PreviewBody {
    #[serde(default)]
    #[schemars(with = "Option<String>")]
    pub workspace_id: Option<WorkspaceId>,
    /// The `spec` of a `terminal.command` rule.
    pub spec: serde_json::Value,
}

/// What a rule would have matched.
#[derive(Debug, Serialize)]
pub struct Preview {
    /// How many of the latest commands were compared.
    pub compared: usize,
    pub matched: usize,
    /// The latest matches, at most ten.
    pub examples: Vec<CommandRow>,
}

/// `POST /command-log/preview`. Changes nothing.
pub async fn preview(
    State(state): State<RemoteState>,
    caller: Caller,
    Ws(default): Ws,
    Json(body): Json<PreviewBody>,
) -> ApiResult<Json<Preview>> {
    let ws = body.workspace_id.unwrap_or(default);
    caller.authorize(Action::RemoteHistory, EntityRef::workspace(ws)).await?;
    let rule = TerminalRule::parse(TERMINAL_COMMAND, &body.spec).map_err(|e| match e {
        forge_core::DomainError::Invalid(m) => ApiError::bad_request(m),
        e => e.into(),
    })?;
    let mut f = CommandLogFilter { workspace: Some(ws), ..CommandLogFilter::default() };
    let mut out = Preview { compared: 0, matched: 0, examples: Vec::new() };

    for _ in 0..PREVIEW_PAGES {
        let rows = state.command_log.commands(&f, MAX_PAGE).await?;
        let hits = matching(&rule, &rows)?;
        out.compared += rows.len();
        out.matched += hits.len();
        let room = PREVIEW_EXAMPLES.saturating_sub(out.examples.len());
        out.examples.extend(hits.into_iter().take(room).cloned());

        match rows.last() {
            Some(last) if rows.len() == MAX_PAGE as usize => {
                f.before = Some((last.command.at, last.command.id.clone()));
            }
            _ => break,
        }
    }

    Ok(Json(out))
}
