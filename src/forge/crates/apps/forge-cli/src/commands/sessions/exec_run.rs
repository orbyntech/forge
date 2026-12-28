//! One run of `forge nodes exec` on one node.

use std::io::{IsTerminal, Write as _};
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio::sync::mpsc::Receiver;
use tokio_tungstenite::tungstenite::Message;

use super::exec::ExecArgs;
use super::gate::{Gate, Seen, refused};
use super::session::{exec_precheck, pick_login, status_of};
use super::unfinished::{LOST, notice, unfinished};
use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::support::lookup::{enc, id_of};
use crate::support::{Ws, open_ws, resolve_node};
use crate::{Global, Target};

/// Largest output kept for `--output json`.
const MAX_JSON_OUTPUT: usize = 16 * 1024 * 1024;

/// How long the input may be silent before we say that the approval waits for it.
const QUIET_INPUT: Duration = Duration::from_secs(2);

/// How a command ended.
#[derive(Debug, Default, Serialize)]
pub(super) struct Done {
    node: Value,
    login: String,
    session: Value,
    pub(super) exit_code: u32,
    /// Only with `-o json`; otherwise the output was printed.
    stdout: String,
    stderr: String,
    truncated: bool,
}

/// The first frame: the command, as words or as one shell line.
#[derive(Debug, Serialize)]
struct ExecFrame<'a> {
    r#type: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    argv: Option<&'a [String]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    command: Option<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    tty: bool,
}

fn exec_frame(a: &ExecArgs) -> ExecFrame<'_> {
    ExecFrame {
        r#type: "exec",
        argv: (!a.shell).then_some(&a.argv),
        command: a.shell.then(|| a.argv.join(" ")),
        tty: a.tty,
    }
}

/// Piped input in pieces, then `None`. A terminal gives none.
fn piped_input(forward: bool) -> Receiver<Option<Vec<u8>>> {
    let (tx, rx) = tokio::sync::mpsc::channel(16);

    tokio::spawn(async move {
        if forward && !std::io::stdin().is_terminal() {
            let mut stdin = tokio::io::stdin();
            let mut buf = vec![0u8; 64 * 1024];

            while let Ok(n) = stdin.read(&mut buf).await {
                if n == 0 || tx.send(Some(buf[..n].to_vec())).await.is_err() {
                    break;
                }
            }
        }

        let _ = tx.send(None).await;
    });

    rx
}

/// The command's output: printed, or kept for `-o json`.
struct Output {
    keep: bool,
    out: Vec<u8>,
    err: Vec<u8>,
}

impl Output {
    fn take(&mut self, tag: u8, data: &[u8]) {
        if self.keep {
            let buf = if tag == 2 { &mut self.err } else { &mut self.out };

            if buf.len() < MAX_JSON_OUTPUT {
                buf.extend_from_slice(data);
            }

            return;
        }

        crate::history::capture::tee(data);

        if tag == 2 {
            let mut e = std::io::stderr();
            let _ = e.write_all(data);
            let _ = e.flush();
        } else {
            let mut o = std::io::stdout();
            let _ = o.write_all(data);
            let _ = o.flush();
        }
    }
}

/// How the connection ended.
struct Ended {
    reason: String,
    code: Option<u32>,
    session: Value,
}

async fn relay(
    ws: &mut Ws,
    gate: &mut Gate<'_>,
    mut stdin: Receiver<Option<Vec<u8>>>,
    output: &mut Output,
) -> Result<Ended> {
    let (mut code, mut session) = (None, Value::Null);

    // `takes_input`: the command runs, or its approval covers its input.
    let (mut ready, mut takes_input, mut stdin_open) = (false, false, true);
    let mut say_quiet = false;

    let reason = loop {
        tokio::select! {
            msg = ws.next() => match msg {
                Some(Ok(Message::Binary(b))) if !b.is_empty() => output.take(b[0], &b[1..]),
                Some(Ok(Message::Text(t))) => {
                    let v = status_of(&t);

                    match gate.see(ws, &v).await? {
                        Seen::Handled => continue,
                        Seen::SendInput => (takes_input, say_quiet) = (true, true),
                        Seen::Other => {}
                    }

                    match v["type"].as_str() {
                        Some("ready") => {
                            (ready, takes_input) = (true, true);
                            session = v["session"].clone();

                            if v["recording"] == true {
                                crate::errln!("The output of this command is kept.");
                            }
                        }
                        Some("exit") => code = v["code"].as_u64().and_then(|c| u32::try_from(c).ok()),
                        Some("error") => return Err(refused(&v)),
                        Some("closed") => break v["reason"].as_str().unwrap_or("closed").to_owned(),
                        Some("notice") => notice(&v, false),
                        _ => {}
                    }
                }
                Some(Ok(Message::Close(_))) | None => break LOST.to_owned(),
                Some(Ok(_)) => {}
                Some(Err(_)) if ready => break LOST.to_owned(),
                Some(Err(e)) => return Err(CliError::new(Exit::Transport, e.to_string())),
            },
            chunk = stdin.recv(), if takes_input && stdin_open => match chunk {
                Some(Some(b)) => {
                    if ws.send(Message::Binary(b.into())).await.is_err() {
                        break LOST.to_owned();
                    }
                }
                Some(None) | None => {
                    stdin_open = false;
                    let _ = ws.send(Message::Text(json!({"type": "eof"}).to_string().into())).await;
                }
            },
            () = tokio::time::sleep(QUIET_INPUT), if say_quiet && stdin_open => {
                say_quiet = false;
                crate::errln!(
                    "forge: the input is approved with the command, so it has to end first; still reading it \
                     (--no-stdin sends none)"
                );
            }
        }
    };

    Ok(Ended { reason, code, session })
}

/// Runs the command on `node` and returns how it ended.
pub(super) async fn run(g: &Global, t: &Target, api: &mut Api, a: &ExecArgs, node: &str) -> Result<Done> {
    let n = resolve_node(api, node).await?;
    let id = id_of(&n);
    let login = pick_login(api, &id, a.login.clone()).await?;
    exec_precheck(api, &id, &login).await?;
    let (cols, rows) = super::tty::term_size();
    let path = format!("/api/v1/servers/{id}/exec?login={}&cols={cols}&rows={rows}&ask=true", enc(&login));
    let mut ws = open_ws(api, t, &path).await?;
    ws.send(Message::Text(serde_json::to_string(&exec_frame(a))?.into()))
        .await
        .map_err(|e| CliError::new(Exit::Transport, e.to_string()))?;
    let mut gate = Gate::new(g, &a.gate, None);
    let node = n["hostname"].clone();

    if a.tty {
        let first = gate.started(&mut ws).await?;
        let exit_code = super::exec_tty::run(&mut ws, &first).await?;

        return Ok(Done { node, login, exit_code, ..Done::default() });
    }

    let mut output = Output { keep: g.output.is_machine(), out: Vec::new(), err: Vec::new() };
    let ended = relay(&mut ws, &mut gate, piped_input(a.nodes.is_empty() && !a.no_stdin), &mut output).await?;
    let _ = ws.close(None).await;

    if ended.code.is_none() && ended.reason != "exited" {
        return Err(unfinished(&ended.reason, ended.session.as_str()));
    }

    Ok(Done {
        node,
        login,
        session: ended.session,
        exit_code: ended.code.unwrap_or(255),
        truncated: output.out.len() >= MAX_JSON_OUTPUT || output.err.len() >= MAX_JSON_OUTPUT,
        stdout: String::from_utf8_lossy(&output.out).into_owned(),
        stderr: String::from_utf8_lossy(&output.err).into_owned(),
    })
}
