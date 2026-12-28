//! Asking the client for a reason, for the input, and whether to wait.

use std::time::Duration;

use axum::extract::ws::{Message, WebSocket};
use forge_core::remote_requests::{
    LONGEST_REQUEST, MOST_INPUT, MOST_SHELL_MINUTES, RequestStatus, SHELL_MINUTES, Wanted, checked_reason,
};
use forge_core::{Action, RemoteRequestId, audit_actions};
use forge_remote_policy::NewRequest;
use forge_secrets::crypto::sha256_hex;
use serde::{Deserialize, Serialize};

use super::super::{Control, send_status};
use super::{Gate, Judged, Passed, Stop, Want};
use crate::api::audit_value::audit_value;
use crate::error_codes;

/// How long a person has to type a reason.
const ANSWER_TIME: Duration = Duration::from_secs(10 * 60);
/// How long the client may be silent while it sends the input.
const INPUT_TIME: Duration = Duration::from_secs(60);

/// It does not start by itself: the client says how to go on.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename = "held")]
struct Held<'a> {
    /// `reason` or `approval`.
    needs: &'static str,
    message: String,
    rules: &'a [String],
    reason_required: bool,
    /// Whether this person can go past the approval.
    break_glass: bool,
    /// Whether it is a shell, which is approved for some minutes.
    shell: bool,
}

/// The client's answer to `held`. An enum, because serde checks the tag of a
/// struct only when it writes one.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Reply {
    Answer(Answer),
}

#[derive(Debug, Deserialize)]
struct Answer {
    #[serde(default)]
    reason: Option<String>,
    /// Whether to wait for an approval, or to end once it is asked for.
    #[serde(default)]
    wait: bool,
    /// How long a shell is needed.
    #[serde(default)]
    minutes: Option<u32>,
    #[serde(default)]
    break_glass: bool,
}

/// The client sends all input now, then `eof`.
#[derive(Debug, Serialize)]
#[serde(tag = "type", rename = "send_input")]
struct SendInput {}

/// The next text or binary frame; pings are answered on the way. A changed
/// window size says nothing yet: the client sends its size again once it is
/// ready. `late` is the end when nothing comes `within` that time.
async fn next(socket: &mut WebSocket, within: Duration, late: Stop) -> Result<Message, Stop> {
    loop {
        match tokio::time::timeout(within, socket.recv()).await {
            Err(_) => return Err(late),
            Ok(Some(Ok(Message::Text(t)))) => match serde_json::from_str(&t) {
                Ok(Control::Ping { t }) => {
                    let _ = send_status(socket, audit_value(&Pong { t })).await;
                }
                Ok(Control::Resize { .. }) => {}
                _ => return Ok(Message::Text(t)),
            },
            Ok(Some(Ok(Message::Binary(b)))) => return Ok(Message::Binary(b)),
            Ok(Some(Ok(Message::Close(_)) | Err(_)) | None) => return Err(Stop::Gone),
            Ok(Some(Ok(_))) => {}
        }
    }
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename = "pong")]
pub(super) struct Pong {
    pub(super) t: Option<f64>,
}

/// Reads all input of a held command.
async fn read_input(socket: &mut WebSocket) -> Result<Vec<u8>, Stop> {
    if !send_status(socket, audit_value(&SendInput {})).await {
        return Err(Stop::Gone);
    }

    let mut input = Vec::new();

    loop {
        let late = Stop::new(
            error_codes::TIMEOUT,
            "the input did not end in time; it is approved with the command, so close it or send none",
        );

        match next(socket, INPUT_TIME, late).await? {
            Message::Binary(b) if input.len() + b.len() > MOST_INPUT => {
                return Err(Stop::new(
                    error_codes::TOO_LARGE,
                    "a command that needs an approval takes at most 10 MB of input; copy the file to the node first",
                ));
            }
            Message::Binary(b) => input.extend_from_slice(&b),
            Message::Text(t) if matches!(serde_json::from_str(&t), Ok(Control::Eof)) => return Ok(input),
            _ => {}
        }
    }
}

/// What the client is told: which rules, and what they ask for.
fn message(judged: &Judged) -> String {
    let because = judged.verdict.because();
    let most = judged.needs.iter().map(|n| n.approvers).max();

    match (most, because.is_empty()) {
        (Some(1), _) => format!("This needs an approval by somebody else ({because})."),
        (Some(n), _) => format!("This needs approvals by {n} other people ({because})."),
        (None, true) => "Your access window asks for a reason.".to_owned(),
        (None, false) => format!("This needs a reason ({because})."),
    }
}

impl Gate<'_> {
    /// Asks the client what to do about what `judged` asks for.
    pub(super) async fn hold(&self, socket: &mut WebSocket, judged: Judged) -> Result<Passed, Stop> {
        let rules = judged.rules();
        let held = Held {
            needs: if judged.needs.is_empty() { "reason" } else { "approval" },
            message: message(&judged),
            rules: &rules,
            reason_required: judged.reason,
            break_glass: !judged.needs.is_empty() && self.may_break_glass().await,
            shell: matches!(self.want, Want::Shell),
        };

        if !send_status(socket, audit_value(&held)).await {
            return Err(Stop::Gone);
        }

        let late = Stop::new(error_codes::REASON_REQUIRED, "nobody answered in time");
        let answer = match next(socket, ANSWER_TIME, late).await? {
            Message::Text(t) => serde_json::from_str(&t).ok().map(|Reply::Answer(a)| a),
            _ => None,
        };

        let Some(answer) = answer else {
            return Err(Stop::new(error_codes::REASON_REQUIRED, "the answer must be {\"type\":\"answer\",…}"));
        };

        let reason = answer.reason.as_deref().filter(|r| !r.trim().is_empty()).map(checked_reason).transpose()?;
        let passed = Passed {
            rules,
            reason,
            window: judged.window.clone(),
            keep_output: judged.verdict.keep_output,
            ..Passed::default()
        };

        if judged.needs.is_empty() {
            return self.with_reason(passed).await;
        }

        if answer.break_glass {
            self.check.caller.authorize(Action::RemoteBreakGlass, self.node()).await?;

            return self.with_reason(Passed { break_glass: true, ..passed }).await;
        }

        self.approved(socket, &judged, &answer, passed).await
    }

    async fn with_reason(&self, passed: Passed) -> Result<Passed, Stop> {
        if passed.reason.is_none() {
            return Err(self.refuse(error_codes::REASON_REQUIRED, "this needs a reason".into()).await);
        }

        Ok(passed)
    }

    /// Finds the approval for exactly this, or asks for one.
    async fn approved(
        &self,
        socket: &mut WebSocket,
        judged: &Judged,
        answer: &Answer,
        passed: Passed,
    ) -> Result<Passed, Stop> {
        if self.line().is_some_and(|l| l.len() > LONGEST_REQUEST) {
            let message = "this command is too long to be approved; put it in a script on the node".to_owned();

            return Err(self.refuse(error_codes::TOO_LARGE, message).await);
        }

        // Empty input is input too: the command must see that it ended.
        let sent = match self.want {
            Want::Command { tty: false, .. } => Some(read_input(socket).await?),
            _ => None,
        };

        let input = sent.as_deref().unwrap_or(&[]);

        let shell = matches!(self.want, Want::Shell);
        let minutes = shell.then(|| answer.minutes.unwrap_or(SHELL_MINUTES).clamp(1, MOST_SHELL_MINUTES));
        let wanted = Wanted {
            requester: self.check.caller.session.user.id,
            kind: self.kind(),
            server_id: Some(self.check.server_id),
            account: self.account.to_owned(),
            container: self.container.map(str::to_owned),
            command_sha256: self.line().map(|l| sha256_hex(l.as_bytes())),
            stdin_sha256: (!input.is_empty()).then(|| sha256_hex(input)),
            tty: matches!(self.want, Want::Command { tty: true, .. }),
            minutes,
            assignment: None,
        };
        let approvals = &self.check.state.approvals;
        let request = match approvals.find(&wanted).await? {
            Some(found) => found,
            None if judged.reason && passed.reason.is_none() => {
                return Err(self.refuse(error_codes::REASON_REQUIRED, "this needs a reason".into()).await);
            }
            None => {
                self.ask(NewRequest {
                    workspace: self.workspace,
                    wanted,
                    command: self.masked(),
                    stdin_bytes: input.len() as u64,
                    reason: passed.reason.clone(),
                    needs: judged.needs.clone(),
                })
                .await?
            }
        };

        if request.status == RequestStatus::Pending {
            self.wait(socket, &request, answer.wait).await?;
        }

        self.still_right(request.id).await?;

        Ok(Passed {
            reason: request.reason.or(passed.reason),
            approval: Some(request.id),
            minutes,
            input: sent,
            ..passed
        })
    }

    async fn ask(&self, new: NewRequest) -> Result<forge_core::remote_requests::RemoteRequest, Stop> {
        let (request, created) = self.check.state.approvals.ask(new).await?;

        if created {
            let details = audit_value(&request);
            self.check
                .caller
                .audit(audit_actions::REMOTE_REQUEST_CREATE, &self.node(), Some(self.workspace), details)
                .await;
        }

        Ok(request)
    }

    /// An approval gives no access: what holds now is looked at again.
    async fn still_right(&self, id: RemoteRequestId) -> Result<(), Stop> {
        if !self.check.holds().await {
            let message = "your access ended while this waited for its approval".to_owned();

            return Err(self.refuse(error_codes::FORBIDDEN, message).await);
        }

        let judged = self.judged().await?;
        let approvals = &self.check.state.approvals;
        let request = approvals.get(id).await?;

        if approvals.covers(&request, &judged.needs).await? {
            return Ok(());
        }

        let message = "the rules changed since this was approved; ask again".to_owned();

        Err(self.refuse(error_codes::APPROVAL_REQUIRED, message).await)
    }
}
