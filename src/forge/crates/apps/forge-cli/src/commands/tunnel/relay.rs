//! Holding an open tunnel and relaying each accepted connection.

use std::sync::Arc;
use std::time::Duration;

use futures::{SinkExt, StreamExt};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::Mutex;
use tokio_tungstenite::tungstenite::Message;

use crate::Target;
use crate::api::Api;
use crate::error::{CliError, Result};
use crate::support::ws_connect;

use super::*;

/// Serves one tunnel until Ctrl-C or the server closes it.
pub(super) async fn hold(t: Target, api: Arc<Mutex<Api>>, token: String, h: Held) {
    let Held { id, listener, mut control, direct } = h;
    let mut last_token = token;
    let mut refresh = tokio::time::interval(Duration::from_secs(60));
    refresh.tick().await;

    // Direct connections: counted for the server's idle check, and ended
    // with the tunnel (they do not pass through the server).
    let active = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let mut conns = tokio::task::JoinSet::new();

    let reason = loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => break "closed here".to_owned(),
            accepted = listener.accept() => match accepted {
                Ok((sock, peer)) if direct => {
                    let (api, id, active) = (api.clone(), id.clone(), active.clone());
                    conns.spawn(async move {
                        active.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        if let Err(e) = crate::tunnel_direct::connect(&api, &id, sock).await {
                            crate::errln!("connection from {peer}: {e}");
                        }
                        active.fetch_sub(1, std::sync::atomic::Ordering::Relaxed);
                    });
                }
                Ok((sock, peer)) => {
                    let (t, api, id) = (t.clone(), api.clone(), id.clone());
                    tokio::spawn(async move {
                        if let Err(e) = relay(&t, &api, &id, sock).await {
                            crate::errln!("connection from {peer}: {e}");
                        }
                    });
                }
                Err(e) => break format!("listening failed: {e}"),
            },
            // Keep the server following this sign-in when the token rotates.
            _ = refresh.tick() => {
                if active.load(std::sync::atomic::Ordering::Relaxed) > 0 {
                    let _ = control.send(Message::Text(json!({ "type": "active" }).to_string().into())).await;
                }
                while conns.try_join_next().is_some() {}
                let fresh = api.lock().await.access_token().await.ok().flatten();
                if let Some(tok) = fresh.filter(|tok| *tok != last_token) {
                    let frame = json!({ "type": "refresh", "token": tok }).to_string();
                    let _ = control.send(Message::Text(frame.into())).await;
                    last_token = tok;
                }
            }
            msg = control.next() => match msg {
                Some(Ok(Message::Text(text))) => {
                    let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
                    if v["type"] == "closed" {
                        break format!("closed by the server ({})", v["reason"].as_str().unwrap_or("unknown"));
                    }
                }
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break "the server closed the tunnel".to_owned(),
                Some(Ok(_)) => {}
            },
        }
    };

    conns.abort_all();
    let _ = control.close(None).await;
    crate::errln!("Tunnel {id}: {reason}");
}

/// One accepted connection: a WebSocket per connection, bytes both ways.
async fn relay(t: &Target, api: &Arc<Mutex<Api>>, id: &str, sock: TcpStream) -> Result<()> {
    let _ = sock.set_nodelay(true);
    let token = api.lock().await.access_token().await?.ok_or_else(|| CliError::auth("not signed in"))?;
    let ws = ws_connect(t, &token, &format!("/api/v1/tunnels/{id}/connect")).await?;
    let (mut ws_tx, mut ws_rx) = ws.split();
    let (mut rd, mut wr) = sock.into_split();

    // Each direction ends on its own (half-close): local EOF sends `eof` and
    // keeps receiving; the server's `eof` ends our writes. A closed socket
    // (the tunnel ended) stops both.
    let closed = tokio::sync::Notify::new();
    let up = async {
        let mut buf = vec![0u8; 64 * 1024];

        loop {
            tokio::select! {
                r = rd.read(&mut buf) => match r {
                    Ok(0) | Err(_) => {
                        let eof = json!({ "type": "eof" }).to_string();
                        let _ = ws_tx.send(Message::Text(eof.into())).await;
                        break;
                    }
                    Ok(n) => {
                        if ws_tx.send(Message::Binary(buf[..n].to_vec().into())).await.is_err() {
                            break;
                        }
                    }
                },
                () = closed.notified() => break,
            }
        }

        ws_tx
    };
    let down = async {
        while let Some(Ok(m)) = ws_rx.next().await {
            match m {
                Message::Binary(b) => {
                    if wr.write_all(&b).await.is_err() {
                        break;
                    }
                }
                Message::Text(text) => {
                    let v: Value = serde_json::from_str(text.as_str()).unwrap_or(Value::Null);
                    if v["type"] == "eof" {
                        // The node's side finished sending.
                        let _ = wr.shutdown().await;
                        return;
                    }

                    if let Some(e) = v["message"].as_str() {
                        crate::errln!("the node refused the connection: {e}");
                    }
                }
                Message::Close(_) => break,
                _ => {}
            }
        }

        let _ = wr.shutdown().await;
        closed.notify_one();
    };
    let (mut ws_tx, ()) = tokio::join!(up, down);
    let _ = ws_tx.close().await;

    Ok(())
}
