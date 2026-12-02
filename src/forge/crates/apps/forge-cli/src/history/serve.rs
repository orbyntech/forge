//! `forge history --html --tail`: the history page served live from
//! 127.0.0.1 on a random port, under an unguessable per-run path. The page
//! polls `entries?from=<n>` for entries other terminals append. Local only:
//! a request needs the path token and a `Host` of this listener (no DNS
//! rebinding); everything else gets 404.

use std::sync::{Arc, PoisonError};

use serde::Serialize;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::Mutex;

use crate::error::{CliError, Exit, Result};
use crate::history::html;
use crate::history::store::{Entry, Store, Tailer};

const HEADERS: &str = "Content-Security-Policy: default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
    Referrer-Policy: no-referrer\r\n\
    X-Content-Type-Options: nosniff\r\n\
    Cache-Control: no-store\r\n\
    Connection: close\r\n";

/// Largest request head read; the page only sends small GETs.
const MAX_REQUEST: usize = 8192;

/// The entries the page knows, and the reader that finds new ones.
struct Live {
    entries: Mutex<Vec<Entry>>,
    tail: Arc<std::sync::Mutex<Tailer>>,
}

#[derive(Serialize)]
struct Batch<'a> {
    entries: &'a [Entry],
    next: usize,
}

/// A bound server, before it starts serving.
pub struct Server {
    listener: TcpListener,
    token: String,
    host: String,
    live: Arc<Live>,
}

impl Server {
    /// Binds 127.0.0.1 on a random port with `entries` already shown.
    pub async fn bind(store: Store, entries: Vec<Entry>) -> Result<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let host = format!("127.0.0.1:{}", listener.local_addr()?.port());
        let tail = tokio::task::spawn_blocking(move || Tailer::from_end(store)).await.map_err(join_err)??;

        Ok(Self {
            listener,
            token: forge_secrets::crypto::random_token::<24>(),
            host,
            live: Arc::new(Live { entries: Mutex::new(entries), tail: Arc::new(std::sync::Mutex::new(tail)) }),
        })
    }

    /// The page URL (contains the per-run token).
    #[must_use]
    pub fn url(&self) -> String {
        format!("http://{}/{}/", self.host, self.token)
    }

    /// Serves until the future is dropped.
    pub async fn run(self) -> Result<()> {
        let me = Arc::new(Handler { token: self.token, host: self.host, live: self.live });

        loop {
            let (sock, _) = self.listener.accept().await?;
            let me = me.clone();

            tokio::spawn(async move {
                // A client that hangs up mid-request only loses its own reply.
                let _ = me.handle(sock).await;
            });
        }
    }
}

struct Handler {
    token: String,
    host: String,
    live: Arc<Live>,
}

impl Handler {
    async fn handle(&self, mut sock: TcpStream) -> Result<()> {
        let mut buf = vec![0u8; MAX_REQUEST];
        let mut n = 0;

        // Read until the end of the request head.
        while n < buf.len() && !buf[..n].windows(4).any(|w| w == b"\r\n\r\n") {
            let got = sock.read(&mut buf[n..]).await?;

            if got == 0 {
                break;
            }

            n += got;
        }

        let head = String::from_utf8_lossy(&buf[..n]).into_owned();
        let reply = match self.route(&head) {
            Some(Route::Page) => self.page().await,
            Some(Route::Entries(from)) => self.entries(from).await?,
            None => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
        };

        sock.write_all(reply.as_bytes()).await?;
        sock.shutdown().await?;

        Ok(())
    }

    fn route(&self, head: &str) -> Option<Route> {
        let (method, target, host) = parse_head(head)?;

        if method != "GET" || host != self.host {
            return None;
        }

        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let rest = path.strip_prefix('/')?;
        let (token, tail) = rest.split_once('/')?;

        if !forge_secrets::crypto::constant_time_eq(token.as_bytes(), self.token.as_bytes()) {
            return None;
        }

        match tail {
            "" => Some(Route::Page),
            "entries" => {
                let from = query.split('&').find_map(|kv| kv.strip_prefix("from=")).and_then(|v| v.parse().ok());

                Some(Route::Entries(from.unwrap_or(0)))
            }
            _ => None,
        }
    }

    async fn page(&self) -> String {
        let entries = self.live.entries.lock().await;
        let body = html::render(&entries, true, None);

        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n{HEADERS}Content-Length: {}\r\n\r\n{body}",
            body.len()
        )
    }

    async fn entries(&self, from: usize) -> Result<String> {
        // Pick up what other terminals appended since the last poll.
        let tail = self.live.tail.clone();
        let fresh = tokio::task::spawn_blocking(move || tail.lock().unwrap_or_else(PoisonError::into_inner).poll())
            .await
            .map_err(join_err)??;
        let mut entries = self.live.entries.lock().await;
        entries.extend(fresh);

        let from = from.min(entries.len());
        let batch = Batch { entries: &entries[from..], next: entries.len() };
        let body = serde_json::to_string(&batch).map_err(|e| CliError::new(Exit::General, e.to_string()))?;

        Ok(format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\n{HEADERS}Content-Length: {}\r\n\r\n{body}",
            body.len()
        ))
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Route {
    Page,
    Entries(usize),
}

/// `(method, target, host)` from a request head.
fn parse_head(head: &str) -> Option<(&str, &str, &str)> {
    let mut lines = head.split("\r\n");
    let mut first = lines.next()?.split(' ');
    let method = first.next()?;
    let target = first.next()?;
    let host = lines.find_map(|l| {
        let (k, v) = l.split_once(':')?;

        k.trim().eq_ignore_ascii_case("host").then_some(v.trim())
    })?;

    Some((method, target, host))
}

fn join_err(e: tokio::task::JoinError) -> CliError {
    CliError::new(Exit::General, format!("history reader stopped: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn handler() -> Handler {
        let tmp = std::env::temp_dir().join("forge-history-route-test-unused");
        let tail = Tailer::from_end(Store::at(tmp)).expect("tailer");

        Handler {
            token: "tok123".into(),
            host: "127.0.0.1:5000".into(),
            live: Arc::new(Live { entries: Mutex::new(Vec::new()), tail: Arc::new(std::sync::Mutex::new(tail)) }),
        }
    }

    #[test]
    fn routes_need_the_token_and_our_host() {
        let h = handler();
        let req = |target: &str, host: &str| format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n");

        assert_eq!(h.route(&req("/tok123/", "127.0.0.1:5000")), Some(Route::Page));
        assert_eq!(h.route(&req("/tok123/entries?from=7", "127.0.0.1:5000")), Some(Route::Entries(7)));
        assert_eq!(h.route(&req("/tok124/", "127.0.0.1:5000")), None, "wrong token");
        assert_eq!(h.route(&req("/", "127.0.0.1:5000")), None);
        assert_eq!(h.route(&req("/tok123/", "evil.example:5000")), None, "DNS rebinding");
        assert_eq!(h.route("POST /tok123/ HTTP/1.1\r\nHost: 127.0.0.1:5000\r\n\r\n"), None);
    }

    #[tokio::test]
    async fn serves_page_and_new_entries() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = Store::at(tmp.path().to_path_buf());
        let server = Server::bind(store.clone(), Vec::new()).await.expect("bind");
        let url = server.url();
        let task = tokio::spawn(server.run());

        let get = |path: String| async move {
            let u = url::Url::parse(&path).expect("url");
            let mut s = TcpStream::connect(format!("{}:{}", u.host_str().unwrap_or_default(), u.port().unwrap_or(80)))
                .await
                .expect("connect");
            let host = format!("{}:{}", u.host_str().unwrap_or_default(), u.port().unwrap_or(80));

            let target = match u.query() {
                Some(q) => format!("{}?{q}", u.path()),
                None => u.path().to_owned(),
            };

            s.write_all(format!("GET {target} HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes()).await.expect("write");
            let mut out = String::new();
            s.read_to_string(&mut out).await.expect("read");
            out
        };

        let page = get(url.clone()).await;
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("\"live\":true"), "{page}");

        store.append(&crate::history::store::tests::entry("x1", 1, 0, "hi"), 1_764_633_600_000).expect("append");
        let batch = get(format!("{url}entries?from=0")).await;
        assert!(batch.contains("\"id\":\"x1\"") && batch.contains("\"next\":1"), "{batch}");

        task.abort();
    }
}
