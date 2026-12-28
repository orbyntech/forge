//! `forge nodes exec`: one command on a node.

use std::io::{IsTerminal, Write as _};

use clap::Args;
use futures::{SinkExt, StreamExt};
use serde::Serialize;
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio_tungstenite::tungstenite::Message;

use super::session::{exec_precheck, pick_login, status_of};
use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::support::lookup::enc;
use crate::support::{open_ws, resolve_node};
use crate::{Global, connect, target};

/// Largest output kept for `--output json`.
const MAX_JSON_OUTPUT: usize = 16 * 1024 * 1024;

#[derive(Args, Debug)]
pub struct ExecArgs {
    pub node: String,
    /// OS login. Default: your login grant's default account, else the
    /// node's first saved login you may use, else root.
    #[arg(long, short = 'l')]
    pub login: Option<String>,
    /// Run the words as one shell command line (pipes, `$VARS`) instead of an argument list.
    #[arg(long)]
    pub shell: bool,
    /// Give the command a terminal, for programs such as `top`, `vim` or `sudo` with a password.
    #[arg(long, short = 't')]
    pub tty: bool,
    /// Exit with the remote command's status (default: 0 once it ran; the status is printed).
    #[arg(long)]
    pub propagate_exit_code: bool,
    /// The command and its arguments.
    #[arg(last = true, required = true)]
    pub argv: Vec<String>,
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

/// Prints a status other than 0, or ends the CLI with it.
pub(super) fn finish(status: u32, propagate: bool) {
    if status == 0 {
        return;
    }

    if propagate {
        crate::exit(i32::try_from(status.min(255)).unwrap_or(255));
    }

    crate::errln!("forge: the remote command exited with status {status}");
}

/// `forge nodes exec`: one command; stdout and stderr apart unless it gets
/// a terminal.
pub async fn exec(g: &Global, a: ExecArgs) -> Result<()> {
    if a.argv.is_empty() {
        return Err(CliError::usage("name the command after `--`, e.g. `forge nodes exec web-01 -- uptime`"));
    }

    if a.tty {
        super::exec_tty::check(g)?;
    }

    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let n = resolve_node(&mut api, &a.node).await?;
    let id = n["id"].as_str().unwrap_or_default().to_owned();
    let login = pick_login(&mut api, &id, a.login.clone()).await?;
    exec_precheck(&mut api, &id, &login).await?;
    let (cols, rows) = super::tty::term_size();
    let path = format!("/api/v1/servers/{id}/exec?login={}&cols={cols}&rows={rows}", enc(&login));
    let mut ws = open_ws(&mut api, &t, &path).await?;
    ws.send(Message::Text(serde_json::to_string(&exec_frame(&a))?.into()))
        .await
        .map_err(|e| CliError::new(Exit::Transport, e.to_string()))?;

    if a.tty {
        finish(super::exec_tty::run(&mut ws).await?, a.propagate_exit_code);

        return Ok(());
    }

    let propagate = a.propagate_exit_code;
    let json_mode = g.output.is_machine();
    let (mut out_buf, mut err_buf) = (Vec::new(), Vec::new());
    let mut code: Option<u32> = None;
    let mut session = Value::Null;

    // Stdin: piped input is forwarded, then end-of-file; a terminal sends none.
    let (stdin_tx, mut stdin_rx) = tokio::sync::mpsc::channel::<Option<Vec<u8>>>(16);

    if std::io::stdin().is_terminal() {
        let _ = stdin_tx.send(None).await;
    } else {
        tokio::spawn(async move {
            let mut stdin = tokio::io::stdin();
            let mut buf = vec![0u8; 64 * 1024];

            loop {
                match stdin.read(&mut buf).await {
                    Ok(0) | Err(_) => {
                        let _ = stdin_tx.send(None).await;
                        break;
                    }
                    Ok(n) => {
                        if stdin_tx.send(Some(buf[..n].to_vec())).await.is_err() {
                            break;
                        }
                    }
                }
            }
        });
    }

    let mut ready = false;
    let mut stdin_open = true;

    let reason = loop {
        tokio::select! {
            msg = ws.next() => match msg {
                Some(Ok(Message::Binary(b))) if !b.is_empty() => {
                    let (tag, data) = (b[0], &b[1..]);
                    if json_mode {
                        let buf = if tag == 2 { &mut err_buf } else { &mut out_buf };
                        if buf.len() < MAX_JSON_OUTPUT {
                            buf.extend_from_slice(data);
                        }
                    } else if tag == 2 {
                        let mut e = std::io::stderr();
                        crate::history::capture::tee(data);
                        let _ = e.write_all(data);
                        let _ = e.flush();
                    } else {
                        let mut o = std::io::stdout();
                        crate::history::capture::tee(data);
                        let _ = o.write_all(data);
                        let _ = o.flush();
                    }
                }
                Some(Ok(Message::Text(t))) => {
                    let v = status_of(&t);
                    match v["type"].as_str() {
                        Some("ready") => {
                            ready = true;
                            session = v["session"].clone();
                        }
                        Some("exit") => code = v["code"].as_u64().and_then(|c| u32::try_from(c).ok()),
                        Some("error") => {
                            return Err(CliError::new(Exit::General, v["message"].as_str().unwrap_or("exec failed").to_owned()));
                        }
                        Some("closed") => break v["reason"].as_str().unwrap_or("closed").to_owned(),
                        _ => {}
                    }
                }
                Some(Ok(Message::Close(_))) | None => break "closed".to_owned(),
                Some(Ok(_)) => {}
                Some(Err(e)) => return Err(CliError::new(Exit::Transport, e.to_string())),
            },
            chunk = stdin_rx.recv(), if ready && stdin_open => match chunk {
                Some(Some(b)) => {
                    if ws.send(Message::Binary(b.into())).await.is_err() {
                        break "client_gone".to_owned();
                    }
                }
                Some(None) | None => {
                    stdin_open = false;
                    let _ = ws.send(Message::Text(json!({"type": "eof"}).to_string().into())).await;
                }
            },
        }
    };

    let _ = ws.close(None).await;

    if reason == "revoked" {
        return Err(CliError::new(Exit::General, "the session was revoked").with_code("revoked"));
    }

    if code.is_none() && reason != "exited" {
        return Err(CliError::new(Exit::General, format!("the command did not finish ({reason})")).with_code(reason));
    }

    let status = code.unwrap_or(255);

    if json_mode {
        out::result(
            g.output,
            &json!({
                "node": n["hostname"], "login": login, "session": session, "exit_code": status,
                "stdout": String::from_utf8_lossy(&out_buf), "stderr": String::from_utf8_lossy(&err_buf),
                "truncated": out_buf.len() >= MAX_JSON_OUTPUT || err_buf.len() >= MAX_JSON_OUTPUT,
            }),
            None,
        );

        if propagate {
            finish(status, true);
        }
    } else {
        finish(status, propagate);
    }

    Ok(())
}
