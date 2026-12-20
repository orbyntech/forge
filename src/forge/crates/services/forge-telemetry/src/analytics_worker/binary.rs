//! Whether the `forge-analytics-worker` binary is installed. Without it the
//! supervisor does not restart in a loop: it logs one error naming the path
//! and checks again every [`RECHECK_EVERY`] until the file appears.

use std::path::Path;
use std::time::Duration;

use tokio::sync::watch;

/// How often a missing binary is looked for again.
pub const RECHECK_EVERY: Duration = Duration::from_secs(30);

/// Whether `path` is a file. An error reading its metadata (missing, no
/// access) counts as not installed: the worker could not start either.
pub async fn installed(path: &Path) -> bool {
    tokio::fs::metadata(path).await.is_ok_and(|m| m.is_file())
}

/// Waits until `path` is installed, checking every `every`. Returns `false`
/// when forge-server shuts down first.
pub async fn wait_installed(path: &Path, every: Duration, shutdown: &mut watch::Receiver<bool>) -> bool {
    loop {
        tokio::select! {
            () = tokio::time::sleep(every) => {
                if installed(path).await {
                    return true;
                }
            }
            _ = shutdown.changed() => return false,
        }
    }
}

#[cfg(test)]
mod tests;
