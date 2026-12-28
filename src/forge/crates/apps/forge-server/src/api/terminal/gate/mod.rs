//! Rules, reasons, approvals and break-glass (D-336), between the checks of
//! a session and its start.
//!
//! A command that no rule holds passes without another frame. For one that
//! is held, a client that asked for it with `ask=true` gets
//! `{"type":"held",…}` and sends `{"type":"answer",…}`; an older client gets
//! an error that says what to do.

mod hold;
mod wait;

use axum::extract::ws::WebSocket;
use axum::http::StatusCode;
use forge_core::access_windows::AccessTimes;
use forge_core::remote_requests::{BreakGlass, Need, RequestKind};
use forge_core::remote_rules::RuleResult;
use forge_core::{AccessRequest, Action, EntityRef, RemoteRequestId, Timestamp, WorkspaceId, audit_actions};
use forge_remote_policy::commands::{Analysis, Sent, analyse};
use forge_remote_policy::rules::{Asked, Attempt, Line, Verdict};
use serde::Serialize;

use super::{Recheck, end_unstarted};
use crate::api::areas::Remote;
use crate::api::audit_value::audit_value;
use crate::error::{ApiError, ApiResult};
use crate::error_codes;

/// The longest command named in the audit entry of a refusal, in characters.
const REFUSED_COMMAND: usize = 300;

/// What somebody wants to start.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Want<'a> {
    Command {
        /// The line as the node's shell gets it.
        line: &'a str,
        /// The words it was sent as, if it was.
        words: Option<&'a [String]>,
        tty: bool,
    },
    Shell,
}

/// One attempt, checked before it starts.
pub(crate) struct Gate<'a> {
    pub(crate) check: &'a Recheck<'a>,
    pub(crate) workspace: WorkspaceId,
    /// Empty in a container that is reached without an account.
    pub(crate) account: &'a str,
    pub(crate) container: Option<&'a str>,
    pub(crate) want: Want<'a>,
    /// Whether the client can answer `held`.
    pub(crate) asks: bool,
}

/// What let it pass, for the audit log.
#[derive(Debug, Default, Serialize)]
pub(crate) struct Passed {
    /// The rules that asked for something.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) rules: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) approval: Option<RemoteRequestId>,
    /// The access window that sets approvals aside.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) window: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) break_glass: bool,
    /// How long an approved shell may stay open.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) minutes: Option<u32>,
    /// Whether a rule keeps the output.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub(crate) keep_output: bool,
    /// The input that was sent, and approved, before the start.
    #[serde(skip)]
    pub(crate) input: Option<Vec<u8>>,
}

impl Passed {
    /// When an approved shell ends.
    pub(crate) fn until(&self, state: &Remote) -> Option<Timestamp> {
        self.minutes.map(|m| state.clock.now().plus(std::time::Duration::from_secs(u64::from(m) * 60)))
    }
}

/// Why it does not start.
pub(crate) enum Stop {
    /// The client went away.
    Gone,
    Refused(ApiError, &'static str),
}

impl From<ApiError> for Stop {
    fn from(e: ApiError) -> Self {
        Self::Refused(e, "refused")
    }
}

impl From<Stop> for ApiError {
    fn from(s: Stop) -> Self {
        match s {
            Stop::Refused(e, _) => e,
            Stop::Gone => Self::bad_request("the client went away"),
        }
    }
}

impl From<forge_core::DomainError> for Stop {
    fn from(e: forge_core::DomainError) -> Self {
        ApiError::from(e).into()
    }
}

impl Stop {
    pub(crate) fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self::Refused(ApiError::new(StatusCode::FORBIDDEN, code, message.into()), code)
    }

    /// Tells the client.
    pub(crate) async fn tell(&self, socket: &mut WebSocket) {
        if let Self::Refused(e, reason) = self {
            end_unstarted(socket, e, reason).await;
        }
    }
}

/// What the rules and the access windows ask for.
struct Judged {
    verdict: Verdict,
    needs: Vec<Need>,
    reason: bool,
    window: Option<String>,
}

impl Judged {
    fn new(verdict: Verdict, times: &AccessTimes) -> Self {
        let window = times.skips_approval().filter(|_| !verdict.needs.is_empty()).map(|w| w.name.clone());

        Self {
            needs: if window.is_some() { Vec::new() } else { verdict.needs.clone() },
            reason: verdict.reason || times.reason_required(),
            verdict,
            window,
        }
    }

    fn free(&self) -> bool {
        self.needs.is_empty() && !self.reason
    }

    /// The rules that ask for something.
    fn rules(&self) -> Vec<String> {
        let asks = self.verdict.matched.iter().filter(|m| m.result != RuleResult::Allow);

        asks.map(|m| m.name.clone()).collect()
    }
}

impl Gate<'_> {
    fn node(&self) -> EntityRef {
        EntityRef::server(self.check.server_id)
    }

    fn line(&self) -> Option<&str> {
        match self.want {
            Want::Command { line, .. } => Some(line),
            Want::Shell => None,
        }
    }

    fn kind(&self) -> RequestKind {
        match (self.container, self.want) {
            (Some(_), _) => RequestKind::Container,
            (None, Want::Command { .. }) => RequestKind::Command,
            (None, Want::Shell) => RequestKind::Shell,
        }
    }

    /// The command with secrets masked.
    fn masked(&self) -> Option<String> {
        self.line().map(forge_secrets::redact::text)
    }

    async fn judge(&self) -> ApiResult<Judged> {
        let analysis: Option<Analysis> = match self.want {
            Want::Command { words: Some(words), .. } => Some(analyse(Sent::Words(words))),
            Want::Command { line, .. } => Some(analyse(Sent::Line(line))),
            Want::Shell => None,
        };

        let line = self.line().zip(analysis.as_ref()).map(|(text, analysis)| Line { text, analysis });
        let attempt = match (self.container, line) {
            (Some(_), line) => Attempt::Container(line),
            (None, Some(line)) => Attempt::Command(line),
            (None, None) => Attempt::Shell,
        };

        let (state, caller) = (self.check.state, self.check.caller);
        let asked = Asked {
            user: caller.session.user.id,
            workspace: self.workspace,
            server: self.check.server_id,
            account: if self.container.is_some() { "" } else { self.account },
            attempt,
        };
        let verdict = state.rules.judge(&asked).await?;
        let request = AccessRequest::new(caller.principal(), self.check.action, self.node(), caller.ctx());
        let times = state.authz.access_times(&request).await?;

        Ok(Judged::new(verdict, &times))
    }

    /// Refuses, with an entry in the audit log.
    async fn refuse(&self, code: &'static str, message: String) -> Stop {
        let why = match self.masked() {
            Some(c) => format!("{message}: {}", c.chars().take(REFUSED_COMMAND).collect::<String>()),
            None => message.clone(),
        };

        let action = if self.line().is_some() && self.container.is_none() {
            audit_actions::TERMINAL_EXEC
        } else {
            self.check.action.as_str()
        };

        self.check.caller.audit_denied(action, &self.node(), Some(self.workspace), &why).await;

        Stop::new(code, message)
    }

    /// Refuses what a rule blocks.
    async fn judged(&self) -> Result<Judged, Stop> {
        let judged = self.judge().await?;

        if judged.verdict.result == RuleResult::Block {
            let message = format!("a rule blocks this: {}", judged.verdict.because());

            return Err(self.refuse(error_codes::BLOCKED_BY_RULE, message).await);
        }

        Ok(judged)
    }

    /// Whether it may start without anybody being asked, for a client that
    /// cannot be: a command through a node's Docker API.
    pub(crate) async fn free(&self) -> ApiResult<()> {
        let judged = self.judged().await?;

        if judged.free() { Ok(()) } else { Err(self.unanswered(&judged).await.into()) }
    }

    /// The refusal for a client that cannot answer.
    async fn unanswered(&self, judged: &Judged) -> Stop {
        let how = "update the Forge CLI, or use the console, where you can give a reason and wait for an approval";

        if judged.needs.is_empty() {
            self.refuse(error_codes::REASON_REQUIRED, format!("this needs a reason; {how}")).await
        } else {
            let rules = judged.verdict.because();

            self.refuse(error_codes::APPROVAL_REQUIRED, format!("this needs an approval ({rules}); {how}")).await
        }
    }

    /// Lets it pass, or says why not. May wait for people.
    pub(crate) async fn pass(&self, socket: &mut WebSocket) -> Result<Passed, Stop> {
        let judged = self.judged().await?;

        if judged.free() {
            let keep_output = judged.verdict.keep_output;

            return Ok(Passed { window: judged.window, keep_output, ..Passed::default() });
        }

        if !self.asks {
            return Err(self.unanswered(&judged).await);
        }

        self.hold(socket, judged).await
    }

    /// Uses the approval for `session`, or notes the break-glass, right
    /// before it starts. Without this it must not start.
    pub(crate) async fn claim(&self, passed: &Passed, session: &str) -> Result<(), Stop> {
        let approvals = &self.check.state.approvals;

        if let Some(id) = passed.approval
            && !approvals.take(id, session).await?
        {
            let message = "this approval was used already, or its time passed; ask again".to_owned();

            return Err(self.refuse(error_codes::APPROVAL_USED, message).await);
        }

        let reason = match (passed.break_glass, &passed.reason) {
            (false, _) => return Ok(()),
            (true, Some(reason)) => reason.clone(),
            (true, None) => return Err(Stop::new(error_codes::REASON_REQUIRED, "break-glass needs a reason")),
        };

        let caller = self.check.caller;
        let entry = BreakGlass {
            session: session.to_owned(),
            workspace_id: self.workspace,
            server_id: self.check.server_id,
            user_id: caller.session.user.id,
            account: self.account.to_owned(),
            kind: self.kind(),
            command: self.masked(),
            reason,
            at: self.check.state.clock.now(),
            reviewed_by: None,
            reviewed_at: None,
            note: None,
        };
        caller
            .audit_first(audit_actions::REMOTE_BREAK_GLASS, &self.node(), Some(self.workspace), audit_value(&entry))
            .await?;
        approvals.broke_glass(&entry).await?;

        Ok(())
    }

    /// Whether the caller may use break-glass here; nothing is audited.
    async fn may_break_glass(&self) -> bool {
        self.check.caller.can(Action::RemoteBreakGlass, self.node()).await
    }
}
