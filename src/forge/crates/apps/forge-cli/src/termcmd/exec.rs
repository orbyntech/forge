//! `forge nodes exec`: one command on a node, without a terminal.

use std::io::{IsTerminal, Write as _};

use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::AsyncReadExt;
use tokio_tungstenite::tungstenite::Message;

use super::session::{pick_login, precheck, status_of};
use super::ws::open_ws;
use crate::admincmd::enc;
use crate::cmds::resolve_node;
use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::{Global, connect, target};

/// Largest output kept for `--output json`.
const MAX_JSON_OUTPUT: usize = 16 * 1024 * 1024;

/// `forge nodes exec`: one command, no terminal; stdout and stderr apart.
pub async fn exec(
    g: &Global,
    node: &str,
    login: Option<String>,
    shell: bool,
    propagate: bool,
    argv: Vec<String>,
) -> Result<()> {
    if argv.is_empty() {
        return Err(CliError::usage("name the command after `--`, e.g. `forge nodes exec web-01 -- uptime`"));
    }

    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let n = resolve_node(&mut api, node).await?;
    let id = n["id"].as_str().unwrap_or_default().to_owned();
    let login = pick_login(&mut api, &id, login).await?;
    precheck(&mut api, &id, &login).await?;
    let mut ws = open_ws(&mut api, &t, &format!("/api/v1/servers/{id}/exec?login={}", enc(&login))).await?;
    let first =
        if shell { json!({"type": "exec", "command": argv.join(" ")}) } else { json!({"type": "exec", "argv": argv}) };
    ws.send(Message::Text(first.to_string().into()))
        .await
        .map_err(|e| CliError::new(Exit::Transport, e.to_string()))?;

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
    } else if status != 0 && !propagate {
        crate::errln!("forge: the remote command exited with status {status}");
    }

    if propagate && status != 0 {
        crate::exit(i32::try_from(status.min(255)).unwrap_or(255));
    }

    Ok(())
}
