//! The listen addresses, binding with back-off and serving each address.

use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::Arc;
use std::time::{Duration, Instant};

use hyper_util::rt::{TokioIo, TokioTimer};
use tokio::net::TcpListener;
use tokio::sync::{Semaphore, watch};

use super::*;
use crate::telemetry::spool::Spool;

/// The addresses to listen on: loopback, the Docker bridge gateway and an
/// extra (mesh) address. Wildcard, multicast and public addresses other
/// than an explicit extra one are never included.
#[must_use]
pub fn addresses(gateway: Option<IpAddr>, extra: Option<IpAddr>) -> Vec<SocketAddr> {
    let mut v = vec![SocketAddr::from((Ipv4Addr::LOCALHOST, PORT))];
    let usable = |ip: &IpAddr| !ip.is_unspecified() && !ip.is_multicast() && !ip.is_loopback();

    let private = |ip: &IpAddr| match ip {
        IpAddr::V4(v4) => v4.is_private(),
        IpAddr::V6(_) => false,
    };

    for ip in [gateway.filter(|g| usable(g) && private(g)), extra.filter(usable)].into_iter().flatten() {
        let a = SocketAddr::new(ip, PORT);
        if !v.contains(&a) {
            v.push(a);
        }
    }

    v
}

/// Serves one bound address until `stop`.
pub(super) async fn serve(
    listener: TcpListener,
    spool: Arc<Spool>,
    gate: Arc<Gate>,
    slots: Arc<Semaphore>,
    mut stop: watch::Receiver<bool>,
) {
    loop {
        let (tcp, _) = tokio::select! {
            r = listener.accept() => match r {
                Ok(v) => v,
                Err(e) => {
                    tracing::debug!(error = %e, "log listener accept failed");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
            _ = stop.changed() => return,
        };

        // Over the connection limit the new connection is closed at once.
        let Ok(permit) = slots.clone().try_acquire_owned() else { continue };
        let local = tcp.local_addr().map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |a| a.ip());
        let (spool, gate) = (spool.clone(), gate.clone());
        tokio::spawn(async move {
            let svc = hyper::service::service_fn(move |req| {
                let (spool, gate) = (spool.clone(), gate.clone());
                async move { Ok::<_, Infallible>(handle(&spool, &gate, local, req).await) }
            });
            let conn = hyper::server::conn::http1::Builder::new()
                .timer(TokioTimer::new())
                .header_read_timeout(HEADER_TIMEOUT)
                .serve_connection(TokioIo::new(tcp), svc);
            let _ = tokio::time::timeout(Duration::from_secs(120), conn).await;
            drop(permit);
        });
    }
}

/// First wait before binding an address that failed again.
pub(super) const RETRY_FIRST: Duration = Duration::from_secs(60);
/// Longest wait between binds of an address that keeps failing.
const RETRY_MAX: Duration = Duration::from_secs(15 * 60);

/// Addresses that failed to bind. A transient failure (the port is taken)
/// is retried with back-off: the first failure is a warning, later ones are
/// debug lines. An address that is not on this host at all
/// (`EADDRNOTAVAIL`) is not retried while it stays wanted: a node that runs
/// in a container and uses the host's Docker socket is told the host's
/// bridge gateway, which is not an address inside the container. A new
/// gateway is a new address and is tried again.
#[derive(Debug, Default)]
pub(super) struct Retries(HashMap<SocketAddr, (u32, Instant)>, std::collections::HashSet<SocketAddr>);

/// How one failed bind is logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum BindLog {
    /// The first failure of an address that exists: a warning.
    Warn,
    /// A later failure: a debug line.
    Debug,
    /// The address is not on this host: one info line, then no retries.
    NotHere,
}

impl Retries {
    /// Whether `a` may be bound at `now`.
    pub(super) fn due(&self, a: &SocketAddr, now: Instant) -> bool {
        !self.1.contains(a) && self.0.get(a).is_none_or(|(_, next)| now >= *next)
    }

    /// Records a failed bind of `a` with `e`; how to log it.
    pub(super) fn on_error(&mut self, a: SocketAddr, e: &std::io::Error, now: Instant) -> BindLog {
        if e.kind() == std::io::ErrorKind::AddrNotAvailable {
            self.0.remove(&a);
            self.1.insert(a);

            return BindLog::NotHere;
        }

        if self.failed(a, now) { BindLog::Warn } else { BindLog::Debug }
    }

    /// Records a failed bind; true for the first failure (log it loudly).
    pub(super) fn failed(&mut self, a: SocketAddr, now: Instant) -> bool {
        let n = self.0.get(&a).map_or(0, |(n, _)| *n).saturating_add(1);
        let wait = RETRY_FIRST.saturating_mul(1 << (n - 1).min(4)).min(RETRY_MAX);
        self.0.insert(a, (n, now + wait));

        n == 1
    }

    /// Forgets `a` (bound, or no longer wanted).
    pub(super) fn clear(&mut self, a: &SocketAddr) {
        self.0.remove(a);
        self.1.remove(a);
    }

    /// Forgets every address not in `want`.
    pub(super) fn keep(&mut self, want: &[SocketAddr]) {
        self.0.retain(|a, _| want.contains(a));
        self.1.retain(|a| want.contains(a));
    }

    /// When the next failed address is due.
    pub(super) fn next(&self) -> Option<Instant> {
        self.0.values().map(|(_, at)| *at).min()
    }
}

/// Keeps one accept loop per wanted address; rebinds when the set changes
/// (the gateway appears with Docker) and retries addresses that failed to
/// bind, waiting longer after each failure ([`Retries`]).
pub async fn run(
    spool: Arc<Spool>,
    gate: Arc<Gate>,
    mut wanted: watch::Receiver<Vec<SocketAddr>>,
    mut shutdown: watch::Receiver<bool>,
) {
    let slots = Arc::new(Semaphore::new(MAX_CONNECTIONS));
    let mut bound: HashMap<SocketAddr, watch::Sender<bool>> = HashMap::new();
    let mut retries = Retries::default();

    loop {
        let want = wanted.borrow_and_update().clone();
        bound.retain(|a, stop| {
            let keep = want.contains(a);
            if !keep {
                let _ = stop.send(true);
                tracing::info!(addr = %a, "log listener stopped");
            }

            keep
        });
        retries.keep(&want);
        let now = Instant::now();

        for a in want.iter().filter(|a| !a.ip().is_unspecified()) {
            if bound.contains_key(a) || !retries.due(a, now) {
                continue;
            }

            match TcpListener::bind(a).await {
                Ok(l) => {
                    let (tx, rx) = watch::channel(false);
                    tokio::spawn(serve(l, spool.clone(), gate.clone(), slots.clone(), rx));
                    bound.insert(*a, tx);
                    retries.clear(a);
                    tracing::info!(addr = %a, "log listener listening");
                }
                Err(e) => match retries.on_error(*a, &e, now) {
                    BindLog::NotHere => tracing::info!(
                        addr = %a,
                        "the Docker bridge gateway is not an address of this host (a node in a container?); \
                         containers here cannot send logs to forge-node:5341; not retrying until the gateway changes"
                    ),
                    BindLog::Warn => {
                        tracing::warn!(addr = %a, error = %e, "log listener cannot bind; retrying with back-off");
                    }
                    BindLog::Debug => tracing::debug!(addr = %a, error = %e, "log listener still cannot bind"),
                },
            }
        }

        let wake = retries.next().map_or(RETRY_MAX, |at| at.saturating_duration_since(Instant::now()));
        tokio::select! {
            r = wanted.changed() => if r.is_err() { break },
            _ = shutdown.changed() => break,
            () = tokio::time::sleep(wake) => {}
        }
    }

    for stop in bound.values() {
        let _ = stop.send(true);
    }
}
