//! The listener loop and the background tasks that close sessions whose grant changed.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use forge_files::FileService;
use russh::server::Handle;
use russh::{MethodKind, MethodSet};
use tokio::net::TcpListener;
use tokio::sync::watch;

use crate::HostKey;
use crate::limits::{Sessions, Throttle};
use crate::ssh_session::SshSession;

/// How often open sessions are checked against their grant.
const SWEEP: Duration = Duration::from_secs(5);

#[derive(Debug)]
pub(crate) struct Shared {
    pub(crate) files: Arc<FileService>,
    pub(crate) throttle: Throttle,
    pub(crate) sessions: Sessions,
}

/// Serves SFTP on `listener` until `shutdown` turns true.
pub async fn serve(
    listener: TcpListener,
    host_key: Arc<HostKey>,
    files: Arc<FileService>,
    mut shutdown: watch::Receiver<bool>,
) {
    let config = Arc::new(russh::server::Config {
        keys: vec![host_key.key.clone()],
        methods: MethodSet::from(&[MethodKind::Password][..]),
        auth_rejection_time: Duration::from_secs(1),
        auth_rejection_time_initial: Some(Duration::from_millis(0)),
        max_auth_attempts: 3,
        inactivity_timeout: Some(Duration::from_secs(30 * 60)),
        keepalive_interval: Some(Duration::from_secs(30)),
        ..Default::default()
    });
    let shared = Arc::new(Shared { files, throttle: Throttle::default(), sessions: Sessions::default() });
    let sweeper = tokio::spawn(sweep(shared.clone()));
    let dropper = tokio::spawn(drop_on_change(shared.clone()));
    let mut next_id = 0u64;

    loop {
        let (stream, peer) = tokio::select! {
            r = listener.accept() => match r {
                Ok(c) => c,
                Err(e) => {
                    tracing::warn!(error = %e, "SFTP accept failed");
                    continue;
                }
            },
            _ = shutdown.changed() => break,
        };

        if shared.throttle.blocked(peer.ip()) {
            continue;
        }

        let _ = stream.set_nodelay(true);
        next_id += 1;
        let handler = SshSession {
            id: next_id,
            peer,
            shared: shared.clone(),
            actor: None,
            channels: HashMap::new(),
            counted: std::collections::HashSet::new(),
        };
        let config = config.clone();
        tokio::spawn(async move {
            match russh::server::run_stream(config, stream, handler).await {
                Ok(session) => {
                    let _ = session.await;
                }
                Err(e) => tracing::debug!(error = %e, "SFTP session ended during setup"),
            }
        });
    }

    sweeper.abort();
    dropper.abort();
}

/// Closes a grant's open sessions as soon as the file service says so
/// (revoked, password reset, or narrowed access).
async fn drop_on_change(shared: Arc<Shared>) {
    let mut rx = shared.files.subscribe_grant_drops();

    loop {
        let grant = match rx.recv().await {
            Ok(g) => g,
            Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                // Missed some: check every open session now.
                sweep_once(&shared).await;
                continue;
            }
            Err(tokio::sync::broadcast::error::RecvError::Closed) => return,
        };

        for handle in shared.sessions.take_grant(&grant) {
            let _ = handle
                .disconnect(
                    russh::Disconnect::ByApplication,
                    "this access was changed or revoked; reconnect".into(),
                    String::new(),
                )
                .await;
        }
    }
}

/// Closes sessions whose grant expired, was revoked, or lost its creator's rights.
async fn sweep(shared: Arc<Shared>) {
    let mut tick = tokio::time::interval(SWEEP);

    loop {
        tick.tick().await;
        sweep_once(&shared).await;
    }
}

async fn sweep_once(shared: &Shared) {
    {
        let open: Vec<(u64, String, Handle)> = shared
            .sessions
            .0
            .lock()
            .map(|m| m.iter().filter_map(|(id, c)| Some((*id, c.grant.clone(), c.handle.clone()?))).collect())
            .unwrap_or_default();
        let mut checked: HashMap<String, bool> = HashMap::new();

        for (id, grant, handle) in open {
            let active = match checked.get(&grant) {
                Some(a) => *a,
                None => {
                    let a = shared.files.grant_is_active(&grant).await;
                    checked.insert(grant.clone(), a);
                    a
                }
            };

            if !active {
                let _ = handle
                    .disconnect(
                        russh::Disconnect::ByApplication,
                        "this access has expired or was revoked".into(),
                        String::new(),
                    )
                    .await;
                shared.sessions.remove(id);
            }
        }
    }
}
