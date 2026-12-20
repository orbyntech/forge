use std::time::Duration;

use tokio::sync::watch;

use super::{installed, wait_installed};

/// A missing file, or a directory in its place, is not installed.
#[tokio::test]
async fn only_a_file_counts_as_installed() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forge-analytics-worker");

    assert!(!installed(&path).await, "missing");
    assert!(!installed(dir.path()).await, "a directory");

    std::fs::write(&path, b"binary").unwrap();
    assert!(installed(&path).await);
}

/// The wait ends when the file appears, and on shutdown without it.
#[tokio::test]
async fn the_wait_ends_when_the_binary_appears_or_on_shutdown() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("forge-analytics-worker");
    let (tx, mut rx) = watch::channel(false);
    let every = Duration::from_millis(10);

    let p = path.clone();
    let waiting = tokio::spawn(async move { wait_installed(&p, every, &mut rx).await });
    std::fs::write(&path, b"binary").unwrap();
    let found = tokio::time::timeout(Duration::from_secs(10), waiting).await.unwrap().unwrap();
    assert!(found, "found once installed");

    let (stop, mut rx) = watch::channel(false);
    let missing = dir.path().join("still-missing");
    let waiting = tokio::spawn(async move { wait_installed(&missing, every, &mut rx).await });
    stop.send(true).unwrap();
    let found = tokio::time::timeout(Duration::from_secs(10), waiting).await.unwrap().unwrap();
    assert!(!found, "shutdown ends the wait");
    drop(tx);
}
