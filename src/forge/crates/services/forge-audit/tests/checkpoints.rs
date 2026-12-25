#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::disallowed_methods,
    reason = "integration tests: unwrap, expect and the wall clock are fine in test code (CLAUDE.md)"
)]

//! Checkpoints of the newest entry (D-303): deleting the newest entries is
//! detected, and a missing key is not replaced silently.

use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use forge_audit::{AuditLog, AuditSigner, CheckpointFiles, CheckpointProblem, Checkpointer};
use forge_core::SystemClock;
use forge_core::mail::AdminNotifier;
use forge_core::model::{AuditEvent, AuditOutcome};
use forge_core::ports::AuditRepository;
use forge_store::Store;

struct Fx {
    log: Arc<AuditLog>,
    store: Store,
    dir: tempfile::TempDir,
}

/// A log with checkpoints in `data` and a second folder `share`.
async fn fx() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("share")).unwrap();
    let store = Store::open_sqlite(&dir.path().join("a.db")).await.unwrap();
    let signer = Arc::new(AuditSigner::generate().unwrap());
    let log = AuditLog::new(Arc::new(store.clone()), signer, Arc::new(SystemClock)).with_checkpoints(files(dir.path()));

    Fx { log: Arc::new(log), store, dir }
}

fn files(dir: &Path) -> CheckpointFiles {
    CheckpointFiles::new(&dir.join("data"), Some(&dir.join("share")))
}

impl Fx {
    async fn append(&self, n: usize) {
        for i in 0..n {
            let event = AuditEvent::new("user:a", "x", format!("workspace:{i}"), AuditOutcome::Success);
            self.log.append(event).await.unwrap();
        }
    }

    async fn delete_from(&self, seq: i64) {
        sqlx::query("DELETE FROM audit_log WHERE seq >= $1").bind(seq).execute(self.store.pool()).await.unwrap();
    }

    fn primary(&self) -> std::path::PathBuf {
        self.dir.path().join("data/audit/checkpoints.jsonl")
    }

    fn copy(&self) -> std::path::PathBuf {
        self.dir.path().join("share/forge-audit-checkpoints.jsonl")
    }
}

#[tokio::test]
async fn deleting_the_newest_entries_is_detected() {
    let f = fx().await;
    f.append(5).await;
    assert!(f.log.verify().await.unwrap().checkpoint.is_none());
    assert_eq!(f.log.checkpoint().await.unwrap(), None);
    f.append(1).await;
    let r = f.log.verify().await.unwrap();
    assert!(r.ok, "{r:?}");
    assert_eq!(r.checkpoint.unwrap().seq, 5);

    f.delete_from(4).await;
    let r = f.log.verify().await.unwrap();
    assert!(!r.ok);
    assert_eq!((r.entries_checked, r.first_invalid.as_ref().unwrap().0), (3, 4), "{r:?}");

    // New entries in their place do not hide it, and no checkpoint covers it up.
    f.append(4).await;
    let r = f.log.verify().await.unwrap();
    assert_eq!((r.ok, r.first_invalid.as_ref().unwrap().0), (false, 5), "{r:?}");
    assert_eq!(f.log.checkpoint().await.unwrap(), Some(CheckpointProblem::Mismatch { seq: 5 }));
    assert!(!f.log.verify().await.unwrap().ok);

    // An operator who restored a backup starts over; the old lines are kept.
    f.log.restart_checkpoints().await.unwrap();
    assert!(std::fs::read_to_string(f.copy()).unwrap().contains("\"seq\":5"));
    assert_eq!(f.log.checkpoint().await.unwrap(), None);
    let r = f.log.verify().await.unwrap();
    assert_eq!((r.ok, r.checkpoint.unwrap().seq), (true, 7));
}

#[tokio::test]
async fn the_second_folder_catches_what_was_removed_here_too() {
    let f = fx().await;
    f.append(4).await;
    f.log.checkpoint().await.unwrap();
    f.delete_from(3).await;
    std::fs::remove_file(f.primary()).unwrap();
    assert_eq!(f.log.verify().await.unwrap().first_invalid.unwrap().0, 3);
}

#[tokio::test]
async fn half_a_line_is_skipped_and_a_forged_one_is_reported() {
    let f = fx().await;
    f.append(2).await;
    f.log.checkpoint().await.unwrap();
    let line = std::fs::read_to_string(f.primary()).unwrap();
    std::fs::write(f.primary(), "\n{\"seq\":2,\"ha").unwrap();
    assert!(f.log.verify().await.unwrap().ok, "the very first line may be cut off too");

    std::fs::write(f.primary(), format!("{line}{{\"seq\":3,\"ha")).unwrap();
    let r = f.log.verify().await.unwrap();
    assert_eq!((r.ok, r.checkpoint.unwrap().seq), (true, 2));

    let forged = line.trim().replace("\"seq\":2", "\"seq\":9");
    assert!(forged.contains("\"seq\":9"));
    std::fs::write(f.primary(), format!("{line}{forged}\n")).unwrap();
    let r = f.log.verify().await.unwrap();
    assert!(!r.ok && r.checkpoint_error.is_some(), "{r:?}");
    assert_eq!(f.log.checkpoint().await.unwrap(), Some(CheckpointProblem::Foreign));

    // Much junk after a checkpoint does not hide it.
    std::fs::write(f.primary(), line + &"x\n".repeat(100_000)).unwrap();
    f.delete_from(2).await;
    assert_eq!(f.log.checkpoint().await.unwrap(), Some(CheckpointProblem::Mismatch { seq: 2 }));
}

/// Someone replaced the key and signed a log of their own.
#[tokio::test]
async fn a_replaced_key_is_reported() {
    let f = fx().await;
    f.append(3).await;
    f.log.checkpoint().await.unwrap();
    assert!(files(f.dir.path()).any(), "a new key is not made silently while there are checkpoints");
    f.delete_from(1).await;
    let signer = Arc::new(AuditSigner::generate().unwrap());
    let log =
        AuditLog::new(Arc::new(f.store.clone()), signer, Arc::new(SystemClock)).with_checkpoints(files(f.dir.path()));

    for _ in 0..4 {
        log.append(AuditEvent::new("user:a", "x", "workspace:1", AuditOutcome::Success)).await.unwrap();
    }

    assert_eq!(log.checkpoint().await.unwrap(), Some(CheckpointProblem::Foreign));
    assert!(!log.verify().await.unwrap().ok);

    // The operator who lost the key says so, and it counts from there.
    log.restart_checkpoints().await.unwrap();
    assert!(log.verify().await.unwrap().ok);
    assert_eq!(log.checkpoint().await.unwrap(), None);
}

#[derive(Debug, Default)]
struct Mailbox(Mutex<Vec<String>>);

#[async_trait]
impl AdminNotifier for Mailbox {
    async fn notify_admins(&self, subject: &str, _body: &str) {
        self.0.lock().unwrap().push(subject.to_owned());
    }
}

#[tokio::test]
async fn a_failed_copy_is_told_once_and_made_up_for() {
    let f = fx().await;
    let admins = Arc::new(Mailbox::default());
    let c = Checkpointer { audit: f.log.clone(), admins: admins.clone() };
    let mut known = None;
    let share = f.dir.path().join("share");
    std::fs::remove_dir(&share).unwrap();
    f.append(2).await;

    for _ in 0..2 {
        c.pass(&mut known).await.unwrap();
    }

    assert!(matches!(known, Some(CheckpointProblem::Copy { .. })), "{known:?}");
    assert_eq!(admins.0.lock().unwrap().len(), 1);
    assert!(f.primary().exists() && !share.exists(), "the folder of an unmounted share is not made here");
    let last = f.store.last_entry().await.unwrap().unwrap();
    assert_eq!((last.seq, last.action.as_str()), (3, "audit.checkpoint"), "audited once");

    std::fs::create_dir(&share).unwrap();
    c.pass(&mut known).await.unwrap();
    assert_eq!(known, None);
    assert_eq!(std::fs::read_to_string(f.copy()).unwrap().matches("\"seq\":3").count(), 1);
}

/// The main file fails, as on a full disk: administrators are told once and
/// the second folder still gets the checkpoint.
#[tokio::test]
async fn a_failed_main_file_is_told_once_and_the_copy_is_still_written() {
    let f = fx().await;
    let admins = Arc::new(Mailbox::default());
    let c = Checkpointer { audit: f.log.clone(), admins: admins.clone() };
    let mut known = None;
    f.append(2).await;

    // A file where the folder belongs: it cannot be made.
    let folder = f.primary().parent().unwrap().to_owned();
    std::fs::create_dir_all(folder.parent().unwrap()).unwrap();
    std::fs::write(&folder, "").unwrap();

    for _ in 0..2 {
        c.pass(&mut known).await.unwrap();
    }

    assert!(matches!(known, Some(CheckpointProblem::Write { .. })), "{known:?}");
    assert_eq!(*admins.0.lock().unwrap(), ["Forge cannot write its audit checkpoints"]);
    let last = f.store.last_entry().await.unwrap().unwrap();
    assert_eq!((last.seq, last.action.as_str()), (3, "audit.checkpoint"), "audited once");

    std::fs::remove_file(&folder).unwrap();
    c.pass(&mut known).await.unwrap();
    assert_eq!(known, None);
    assert!(f.primary().exists() && f.copy().exists());
}

#[test]
fn a_missing_key_is_only_made_for_an_empty_log() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("keys/audit.key");
    let e = AuditSigner::load(&path, true).unwrap_err().to_string();
    assert!(e.contains("backup") && !path.exists(), "{e}");
    let key = AuditSigner::load(&path, false).unwrap().verifier().public_key_hex();
    assert_eq!(AuditSigner::load(&path, true).unwrap().verifier().public_key_hex(), key);
}
