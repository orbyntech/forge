//! What a rule asks for before a command or shell starts (D-336): a reason,
//! an approval by somebody else, or neither.
//!
//! The server sends `held`; the answer goes back in one frame. For an
//! approval it then asks for the whole input (`send_input`), which is
//! approved with the command, and sends `waiting` until somebody decides.

use std::io::{BufRead as _, Write as _};

use clap::Args;
use futures::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio_tungstenite::tungstenite::Message;

use super::session::status_of;
use crate::Global;
use crate::error::{CliError, Exit, Result};
use crate::support::{Ws, open_terminal};

/// The flags that answer a rule.
#[derive(Args, Debug, Clone, Default)]
pub struct GateArgs {
    /// Why you need this, for rules and access windows that ask. Without it, a terminal asks you.
    #[arg(long)]
    pub reason: Option<String>,
    /// If it needs an approval: ask for it and end. Once it is approved, run the same again.
    #[arg(long)]
    pub no_wait: bool,
    /// Go past an approval in an emergency (needs `remote.break_glass` and a reason). Everybody who gets alerts hears of it, and somebody else reviews it.
    #[arg(long, conflicts_with = "no_wait")]
    pub break_glass: bool,
}

/// `held`: it does not start by itself.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Held {
    needs: String,
    message: String,
    reason_required: bool,
    break_glass: bool,
}

/// `waiting`: somebody else has to decide.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Waiting {
    request: String,
    expires_at: i64,
    approved: u32,
    needed: u32,
}

#[derive(Debug, Serialize)]
#[serde(tag = "type", rename = "answer")]
struct Answer {
    reason: Option<String>,
    wait: bool,
    minutes: Option<u32>,
    break_glass: bool,
}

/// Answers the server's questions before the start.
pub(super) struct Gate<'a> {
    args: &'a GateArgs,
    /// How long an approved shell is needed.
    minutes: Option<u32>,
    may_ask: bool,
    /// How many had approved when we last said that we wait.
    said: Option<u32>,
}

/// What a frame meant to the gate.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Seen {
    /// It was a question, and is answered.
    Handled,
    /// The server wants the input now, before the command starts.
    SendInput,
    /// It is about something else.
    Other,
}

fn lost(e: impl std::fmt::Display) -> CliError {
    CliError::new(Exit::Transport, e.to_string())
}

fn ask(question: &str) -> Option<String> {
    let (mut input, mut output) = open_terminal().ok()?;
    write!(output, "{question}: ").ok()?;
    output.flush().ok()?;
    let mut line = String::new();
    input.read_line(&mut line).ok()?;

    Some(line.trim().to_owned()).filter(|l| !l.is_empty())
}

/// The error for an `error` frame. A command that a rule stops did not run.
pub(super) fn refused(v: &Value) -> CliError {
    let message = v["message"].as_str().unwrap_or("it could not start").to_owned();
    let code = v["code"].as_str().unwrap_or("error");

    let exit = match code {
        "approval_required" | "approval_pending" => Exit::MfaRequired,
        "blocked_by_rule" | "reason_required" | "approval_denied" | "approval_expired" | "approval_cancelled"
        | "approval_used" | "forbidden" => Exit::Denied,
        _ => Exit::General,
    };

    CliError::new(exit, message).with_code(code)
}

impl<'a> Gate<'a> {
    pub(super) fn new(g: &Global, args: &'a GateArgs, minutes: Option<u32>) -> Self {
        Self { args, minutes, may_ask: !g.non_interactive && !g.output.is_machine(), said: None }
    }

    fn answer(&self, held: &Held) -> Result<Answer> {
        crate::errln!("forge: {}", held.message);
        let needs_reason = held.reason_required || self.args.break_glass;
        let mut reason = self.args.reason.clone().filter(|r| !r.trim().is_empty());

        if reason.is_none() && self.may_ask {
            reason = ask(if needs_reason { "Reason" } else { "Reason (optional)" });
        }

        if reason.is_none() && needs_reason {
            return Err(
                CliError::new(Exit::Denied, "this needs a reason; give it with --reason").with_code("reason_required")
            );
        }

        if held.needs == "approval" && held.break_glass && !self.args.break_glass {
            crate::errln!("forge: in an emergency, --break-glass goes past the approval; it is always reviewed");
        }

        Ok(Answer {
            reason,
            wait: !self.args.no_wait,
            minutes: self.minutes,
            break_glass: self.args.break_glass && held.needs == "approval",
        })
    }

    fn wait(&mut self, w: &Waiting) {
        if self.said == Some(w.approved) {
            return;
        }

        let of = if w.needed > 1 { format!(" ({} of {} approved)", w.approved, w.needed) } else { String::new() };
        let until = crate::out::local_datetime(w.expires_at);

        if self.args.no_wait {
            crate::errln!("forge: request {} waits for an approval until {until}{of}", w.request);
        } else {
            crate::errln!(
                "forge: waiting for an approval until {until}{of}: request {}. Ctrl+C stops waiting, not the \
                 request; `forge nodes requests cancel {}` takes it back",
                w.request,
                w.request
            );
        }

        self.said = Some(w.approved);
    }

    /// Looks at one status frame.
    pub(super) async fn see(&mut self, ws: &mut Ws, v: &Value) -> Result<Seen> {
        match v["type"].as_str() {
            Some("held") => {
                let answer = serde_json::to_string(&self.answer(&Held::deserialize(v)?)?)?;
                ws.send(Message::Text(answer.into())).await.map_err(lost)?;

                Ok(Seen::Handled)
            }
            Some("waiting") => {
                self.wait(&Waiting::deserialize(v)?);

                Ok(Seen::Handled)
            }
            Some("send_input") => Ok(Seen::SendInput),
            _ => Ok(Seen::Other),
        }
    }

    /// For a session on a terminal: waits until it starts, and returns the
    /// frame that says so. The terminal is still in its normal mode.
    pub(super) async fn started(&mut self, ws: &mut Ws) -> Result<Value> {
        loop {
            match ws.next().await {
                Some(Ok(Message::Text(t))) => {
                    let v = status_of(&t);

                    if self.see(ws, &v).await? == Seen::Other {
                        return if v["type"] == "error" { Err(refused(&v)) } else { Ok(v) };
                    }
                }
                Some(Ok(Message::Close(_))) | None => return Err(lost("the server closed the connection")),
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(lost(e)),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_refusal_keeps_its_code() {
        let e = refused(&json!({"type": "error", "code": "blocked_by_rule", "message": "a rule blocks this"}));
        assert_eq!((e.exit, e.code.as_str()), (Exit::Denied, "blocked_by_rule"));
        assert_eq!(refused(&json!({"code": "approval_pending"})).exit, Exit::MfaRequired);
        assert_eq!(refused(&json!({"message": "x"})).exit, Exit::General);
    }
}
