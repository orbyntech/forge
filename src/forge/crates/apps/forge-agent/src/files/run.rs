//! Entry points: an operation run locally or inside a container, and bounded searches.

use forge_core::files::{FileOp, NodeOs, RootSpec};
use serde_json::Value;

use crate::error::{AgentError, AgentResult};

#[cfg(target_os = "linux")]
use super::app_worker;
use super::{OS, Ops, Root};

/// Searches running on this node at once.
const MAX_SEARCHES: usize = 2;

/// Holds one of the [`MAX_SEARCHES`] slots.
struct SearchSlot;

impl SearchSlot {
    fn count() -> &'static std::sync::atomic::AtomicUsize {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        &N
    }

    pub(super) fn take() -> AgentResult<Self> {
        use std::sync::atomic::Ordering;
        let n = Self::count();
        let mut cur = n.load(Ordering::Acquire);

        loop {
            if cur >= MAX_SEARCHES {
                return Err(AgentError::busy("the node is busy with other searches; try again shortly"));
            }

            match n.compare_exchange(cur, cur + 1, Ordering::AcqRel, Ordering::Acquire) {
                Ok(_) => return Ok(Self),
                Err(now) => cur = now,
            }
        }
    }
}

impl Drop for SearchSlot {
    fn drop(&mut self) {
        Self::count().fetch_sub(1, std::sync::atomic::Ordering::AcqRel);
    }
}

/// Lowers the calling thread's CPU (and, by default, I/O) priority.
fn lower_priority() {
    #[cfg(target_os = "linux")]
    {
        // On Linux the nice value is per thread; the I/O priority of a
        // thread without an explicit class follows it.
        let _ = rustix::process::setpriority_process(None, 15);
    }
}

/// Runs a search on its own low-priority thread, so it neither slows
/// management commands nor leaves a pool thread at low priority.
async fn run_search(op: FileOp) -> AgentResult<Value> {
    let slot = SearchSlot::take()?;
    let (tx, rx) = tokio::sync::oneshot::channel();
    std::thread::Builder::new()
        .name("forge-file-search".into())
        .spawn(move || {
            let _slot = slot;
            lower_priority();
            let r = Root::open(op.root(), None).and_then(|root| Ops::new(&root, op.root(), false).run(&op));
            let _ = tx.send(r);
        })
        .map_err(|e| AgentError::failed(format!("cannot start the search: {e}")))?;

    rx.await.map_err(|_| AgentError::failed("the search stopped unexpectedly"))?
}

/// Runs one operation against this node's filesystem.
pub async fn run_async(op: FileOp) -> AgentResult<Value> {
    op.validate().map_err(AgentError::Invalid)?;

    // D-083: an app's folder is worked on as the app's account. A plain
    // directory on an app's folder (from an older control plane) is treated
    // as that app's root; one around or inside app folders is refused.
    let op = match op.root().clone() {
        RootSpec::Dir { .. } if OS == NodeOs::Linux => {
            let spec = op.root().clone().for_linux_apps().map_err(AgentError::Invalid)?;
            op.with_root(spec)
        }
        _ => op,
    };

    if matches!(op.root(), RootSpec::App { .. }) {
        #[cfg(target_os = "linux")]
        return app_worker::run(op).await;
        #[cfg(not(target_os = "linux"))]
        return Err(AgentError::unsupported("app roots need a Linux node"));
    }

    run_local(op).await
}

/// Runs one validated operation in this process, as whoever runs it: root
/// in the helper, or an app's account in its file worker.
pub(crate) async fn run_local(op: FileOp) -> AgentResult<Value> {
    if matches!(op, FileOp::Search { .. }) && !matches!(op.root(), RootSpec::Container { .. }) {
        return run_search(op).await;
    }

    let pid = match op.root() {
        RootSpec::Container { container, .. } => Some(container_pid(container).await?),
        _ => None,
    };

    let spec = op.root().clone();
    let result = tokio::task::spawn_blocking(move || {
        let root = Root::open(op.root(), pid)?;
        Ops::new(&root, op.root(), pid.is_some()).run(&op)
    })
    .await
    .map_err(|_| AgentError::failed("file operation panicked"))?;

    // A container replaced or restarted while the operation ran: say so
    // rather than report a result from another process's filesystem.
    if let (Some(before), RootSpec::Container { container, .. }) = (pid, &spec)
        && container_pid(container).await.ok() != Some(before)
    {
        return Err(AgentError::failed(
            "the container was restarted or replaced during the operation; check the result and retry",
        ));
    }

    result
}

/// Container roots need Docker on a Linux node.
#[cfg(not(unix))]
async fn container_pid(_id: &str) -> AgentResult<u32> {
    Err(AgentError::unsupported("container files are not supported on Windows nodes"))
}

/// The init process of a running container, by exact id.
#[cfg(unix)]
async fn container_pid(id: &str) -> AgentResult<u32> {
    let v = crate::docker::api("GET", &format!("/containers/{id}/json"), None, std::time::Duration::from_secs(10))
        .await?
        .ok_or_else(|| AgentError::not_found("the container was not found"))?;

    if v["Id"].as_str() != Some(id) {
        return Err(AgentError::failed("the container was replaced; reopen it"));
    }

    if v.pointer("/State/Running").and_then(Value::as_bool) != Some(true) {
        return Err(AgentError::failed("the container is not running; start it to browse its files"));
    }

    v.pointer("/State/Pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok())
        .filter(|p| *p > 0)
        .ok_or_else(|| AgentError::failed("the container has no running process"))
}
