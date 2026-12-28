//! `forge nodes exec --tty`: one command on a terminal of its own.

use std::io::{IsTerminal, Write as _};

use futures::{SinkExt, StreamExt};
use tokio_tungstenite::tungstenite::Message;

use super::session::status_of;
use super::tty::{Input, RawMode, spawn_input};
use super::unfinished::{LOST, notice, unfinished};
use crate::Global;
use crate::error::{CliError, Exit, Result};
use crate::support::Ws;

/// Refuses `--tty` where there is no terminal to connect.
pub(super) fn check(g: &Global) -> Result<()> {
    if g.output.is_machine() {
        return Err(CliError::usage("--tty shows the program on your terminal; it does not work with -o json"));
    }

    if !std::io::stdin().is_terminal() || !std::io::stdout().is_terminal() {
        return Err(CliError::usage("--tty needs a terminal; leave it out in scripts and pipes"));
    }

    Ok(())
}

fn general(message: &str, code: &str) -> CliError {
    CliError::new(Exit::General, message.to_owned()).with_code(code.to_owned())
}

/// Connects the terminal to the running command until it ends; returns its
/// exit status.
pub(super) async fn run(ws: &mut Ws) -> Result<u32> {
    #[cfg(windows)]
    let _ = crossterm::ansi_support::supports_ansi();
    let raw = RawMode::enable()?;
    let mut input = spawn_input();
    let mut stdout = std::io::stdout();
    let mut status = None;
    let mut session = None;

    let ended = loop {
        tokio::select! {
            msg = ws.next() => match msg {
                // The first byte says which stream; a terminal has only one.
                Some(Ok(Message::Binary(b))) => {
                    let _ = stdout.write_all(b.get(1..).unwrap_or(&[]));
                    let _ = stdout.flush();
                }
                Some(Ok(Message::Text(t))) => {
                    let v = status_of(&t);

                    match v["type"].as_str() {
                        Some("exit") => status = v["code"].as_u64().and_then(|c| u32::try_from(c).ok()),
                        Some("error") => break Err(general(v["message"].as_str().unwrap_or("exec failed"), "error")),
                        Some("closed") => break Ok(v["reason"].as_str().unwrap_or("closed").to_owned()),
                        Some("ready") => session = v["session"].as_str().map(str::to_owned),
                        Some("notice") => notice(&v, true),
                        _ => {}
                    }
                }
                Some(Ok(Message::Close(_))) | None => break Ok(LOST.to_owned()),
                Some(Ok(_)) => {}
                Some(Err(_)) if session.is_some() => break Ok(LOST.to_owned()),
                Some(Err(e)) => break Err(CliError::new(Exit::Transport, e.to_string())),
            },
            inp = input.recv() => match inp {
                Some(Input::Bytes(b)) => {
                    if ws.send(Message::Binary(b.into())).await.is_err() {
                        break Ok(LOST.to_owned());
                    }
                }
                Some(Input::Resize(cols, rows)) => {
                    let resize = format!(r#"{{"type":"resize","cols":{cols},"rows":{rows}}}"#);
                    let _ = ws.send(Message::Text(resize.into())).await;
                }
                Some(Input::Closed) | None => break Ok("closed".to_owned()),
            },
        }
    };

    let _ = ws.close(None).await;
    drop(raw);

    match (ended?, status) {
        (_, Some(code)) => Ok(code),
        (reason, None) if reason == "exited" => Ok(255),
        (reason, None) => Err(unfinished(&reason, session.as_deref())),
    }
}
