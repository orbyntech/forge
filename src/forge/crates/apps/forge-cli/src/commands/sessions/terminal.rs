//! `forge nodes terminal`: an interactive shell on a node.

use std::io::{IsTerminal, Write as _};

use clap::Args;
use futures::{SinkExt, StreamExt};
use serde_json::json;
use tokio_tungstenite::tungstenite::Message;

use super::gate::{Gate, GateArgs, refused};
use super::session::{pick_login, precheck, status_of};
use super::tty::{Input, RawMode, spawn_input, term_size};
use super::unfinished::notice;
use crate::error::{CliError, Exit, Result};
use crate::support::lookup::enc;
use crate::support::{open_ws, resolve_node};
use crate::{Global, connect, target};

#[derive(Args, Debug)]
pub struct TerminalArgs {
    pub node: String,
    /// OS login. Default: your login grant's default account, else the
    /// node's first saved login you may use, else root.
    #[arg(long, short = 'l')]
    pub login: Option<String>,
    /// If it needs an approval: how long you need the shell (1 to 480, default 60). It closes then.
    #[arg(long)]
    pub minutes: Option<u32>,
    #[command(flatten)]
    pub gate: GateArgs,
}

/// `forge nodes terminal`: an interactive shell on the node.
pub async fn terminal(g: &Global, a: TerminalArgs) -> Result<()> {
    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(CliError::usage("`forge nodes terminal` needs a terminal; use `forge nodes exec` in scripts"));
    }

    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let n = resolve_node(&mut api, &a.node).await?;
    let id = n["id"].as_str().unwrap_or_default().to_owned();
    let login = pick_login(&mut api, &id, a.login).await?;
    precheck(&mut api, &id, &login).await?;
    let (cols, rows) = term_size();
    let path = format!("/api/v1/servers/{id}/terminal?login={}&cols={cols}&rows={rows}&ask=true", enc(&login));
    let mut ws = open_ws(&mut api, &t, &path).await?;
    #[cfg(windows)]
    let _ = crossterm::ansi_support::supports_ansi();
    crate::errln!(
        "Connecting to {login}@{}… (the session ends when the shell exits)",
        n["hostname"].as_str().unwrap_or(&a.node)
    );

    // An answer typed for a rule still needs a normal terminal.
    Gate::new(g, &a.gate, a.minutes).started(&mut ws).await?;
    let raw = RawMode::enable()?;
    let mut input = spawn_input();
    let mut stdout = std::io::stdout();
    let mut outcome: std::result::Result<String, CliError> = Ok("closed".into());

    loop {
        tokio::select! {
            msg = ws.next() => match msg {
                Some(Ok(Message::Binary(b))) => {
                    let _ = stdout.write_all(&b);
                    let _ = stdout.flush();
                }
                Some(Ok(Message::Text(t))) => {
                    let v = status_of(&t);
                    match v["type"].as_str() {
                        Some("error") => {
                            outcome = Err(refused(&v));
                            break;
                        }
                        Some("closed") => {
                            outcome = Ok(v["reason"].as_str().unwrap_or("closed").to_owned());
                            break;
                        }
                        Some("notice") => notice(&v, true),
                        _ => {}
                    }
                }
                Some(Ok(Message::Close(_))) | None => break,
                Some(Ok(_)) => {}
                Some(Err(e)) => {
                    outcome = Err(CliError::new(Exit::Transport, e.to_string()));
                    break;
                }
            },
            inp = input.recv() => match inp {
                Some(Input::Bytes(b)) => {
                    if ws.send(Message::Binary(b.into())).await.is_err() {
                        break;
                    }
                }
                Some(Input::Resize(c, r)) => {
                    let _ = ws.send(Message::Text(json!({"type": "resize", "cols": c, "rows": r}).to_string().into())).await;
                }
                Some(Input::Closed) | None => break,
            },
        }
    }

    let _ = ws.close(None).await;
    drop(raw);

    match outcome {
        Ok(reason) => {
            match reason.as_str() {
                "shell_exited" | "client_closed" | "closed" => crate::errln!("\r\nConnection closed."),
                "window_closed" => crate::errln!("\r\nConnection closed: your access window closed."),
                "approval_ended" => crate::errln!("\r\nConnection closed: the approved time is over."),
                "revoked" => return Err(CliError::new(Exit::General, "the session was revoked").with_code("revoked")),
                other => crate::errln!("\r\nConnection closed ({other})."),
            }

            Ok(())
        }
        Err(e) => Err(e),
    }
}
