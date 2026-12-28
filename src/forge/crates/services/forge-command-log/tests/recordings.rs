//! Recordings over a real store and real files.
#![allow(clippy::unwrap_used, reason = "integration tests: unwrap is fine in test code (CLAUDE.md)")]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use forge_command_log::recordings::{NewRecording, Recordings};
use forge_core::ports::AuditRepository;
use forge_core::remote::TermSize;
use forge_core::terminal_recordings::{RecordingCut, RecordingPolicy, TerminalRecording};
use forge_core::*;
use forge_store::Store;

const DAY: i64 = 86_400_000;

#[derive(Debug)]
struct At(AtomicI64);

impl Clock for At {
    fn now(&self) -> Timestamp {
        Timestamp(self.0.load(Ordering::SeqCst))
    }
}

struct Env {
    recordings: Recordings,
    clock: Arc<At>,
    store: Arc<Store>,
    _dir: tempfile::TempDir,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap());
    let clock = Arc::new(At(AtomicI64::new(1_000)));
    let recordings = common::recordings(store.clone(), dir.path(), clock.clone());

    Env { recordings, clock, store, _dir: dir }
}

fn new(session: &str, most: u64) -> NewRecording {
    NewRecording {
        session: session.repeat(32),
        workspace_id: WorkspaceId::new(),
        server_id: ServerId::new(),
        size: TermSize { cols: 80, rows: 24 },
        most,
    }
}

impl Env {
    async fn ended(&self, session: &str) -> TerminalRecording {
        for _ in 0..500 {
            let r = self.recordings.of(&[session.repeat(32)]).await.unwrap().pop().unwrap();

            if r.ended_at.is_some() {
                return r;
            }

            tokio::time::sleep(Duration::from_millis(10)).await;
        }

        panic!("the recording never ended");
    }
}

#[tokio::test]
async fn a_recording_stops_at_its_limit_and_says_so() {
    let e = env().await;
    let mut tape = e.recordings.start(new("a", 5)).await.unwrap();
    assert_eq!(tape.output(b"abc"), None);
    tape.resized(TermSize { cols: 100, rows: 30 });
    e.clock.0.store(3_500, Ordering::SeqCst);
    assert_eq!(tape.output(b"defg"), Some(RecordingCut::TooLarge));
    assert_eq!(tape.output(b"more"), None, "said once");
    drop(tape);

    let r = e.ended("a").await;
    assert_eq!((r.bytes, r.cut), (5, Some(RecordingCut::TooLarge)));
    let (_, cast) = e.recordings.read(&"a".repeat(32)).await.unwrap();
    assert_eq!(
        cast,
        "{\"version\":2,\"width\":80,\"height\":24,\"timestamp\":1}\n[0.0,\"o\",\"abc\"]\n[0.0,\"r\",\"100x30\"]\n[2.5,\"o\",\"de\"]\n"
    );
}

#[tokio::test]
async fn a_changed_file_is_not_played() {
    let e = env().await;

    for s in ["a", "b"] {
        let mut tape = e.recordings.start(new(s, 1_000)).await.unwrap();
        tape.output(b"rm -rf /srv/shop\r\n");
        drop(tape);
        e.ended(s).await;
    }

    let file = |s: &str| e.recordings.folder.join(format!("{}.rec", s.repeat(32)));
    let whole = std::fs::read_to_string(file("a")).unwrap();
    let read = async |s: &str| e.recordings.read(&s.repeat(32)).await;

    // Cut short, in another order, and one put in place of another.
    let lines: Vec<&str> = whole.lines().collect();
    assert_eq!(lines.len(), 2, "the header, then the output");

    for changed in [lines[0].to_owned(), format!("{}\n{}", lines[1], lines[0])] {
        std::fs::write(file("a"), changed).unwrap();
        assert!(matches!(read("a").await, Err(DomainError::Conflict(_))));
    }

    std::fs::copy(file("b"), file("a")).unwrap();
    assert!(matches!(read("a").await, Err(DomainError::Conflict(_))));
    assert!(read("b").await.is_ok());
    assert!(matches!(e.recordings.read("../../etc").await, Err(DomainError::NotFound(_))));
}

#[tokio::test]
async fn a_crash_keeps_what_was_written_and_time_deletes_it() {
    let e = env().await;

    // A piece is written after three seconds; the server then stops.
    let mut tape = e.recordings.start(new("a", 1_000)).await.unwrap();
    tape.output(b"before the crash");
    let file = e.recordings.folder.join(format!("{}.rec", "a".repeat(32)));

    for _ in 0..1_000 {
        if std::fs::read_to_string(&file).unwrap().lines().count() == 2 {
            break;
        }

        tokio::time::sleep(Duration::from_millis(10)).await;
    }

    e.recordings.restarted(Timestamp(2_000)).await.unwrap();
    let (r, cast) = e.recordings.read(&"a".repeat(32)).await.unwrap();
    assert_eq!(r.cut, Some(RecordingCut::ServerStopped));
    assert!(cast.contains("before the crash"), "{cast}");

    e.clock.0.store(29 * DAY, Ordering::SeqCst);
    assert_eq!(e.recordings.sweep().await.unwrap(), 0);
    e.clock.0.store(30 * DAY + 1_000, Ordering::SeqCst);
    assert_eq!(e.recordings.sweep().await.unwrap(), 1);
    assert!(!file.exists());
    assert!(e.recordings.of(&["a".repeat(32)]).await.unwrap().is_empty());
    drop(tape);
}

#[tokio::test]
async fn text_is_packed_and_files_from_before_still_play() {
    let e = env().await;
    let mut tape = e.recordings.start(new("a", 1 << 20)).await.unwrap();
    let line = b"2026-01-01T00:00:00Z shop INFO request served in 12 ms\r\n".repeat(400);
    tape.output(&line);
    drop(tape);
    let r = e.ended("a").await;
    let file = e.recordings.folder.join(format!("{}.rec", "a".repeat(32)));
    let on_disk = std::fs::metadata(&file).unwrap().len();
    assert!(on_disk * 10 < r.bytes, "{on_disk} of {}", r.bytes);
    assert_eq!(e.recordings.used().await.unwrap(), on_disk);
    assert_eq!(e.recordings.read(&r.session).await.unwrap().1.matches("request served").count(), 400);

    // As 0.1.6 wrote it: encrypted, not packed.
    let old = ["{\"version\":2}\n", "[0.0,\"o\",\"before\"]\n"];
    let sealed: Vec<String> = (0..)
        .zip(old)
        .map(|(i, t)| e.recordings.envelope.seal(t.as_bytes(), &format!("terminal-recording:{}:{i}", r.session)))
        .map(Result::unwrap)
        .collect();
    std::fs::write(&file, sealed.join("\n") + "\n").unwrap();
    assert_eq!(e.recordings.read(&r.session).await.unwrap().1, old.concat());
}

#[tokio::test]
async fn the_oldest_make_room_and_the_audit_log_says_so() {
    let e = env().await;
    assert_eq!(e.recordings.used().await.unwrap(), 0, "no folder yet");
    let file = |s: &str| e.recordings.folder.join(format!("{}.rec", s.repeat(32)));

    // "d" is the oldest, and still runs.
    let open = e.recordings.start(new("d", 10)).await.unwrap();

    for (at, s) in [(2_000, "b"), (3_000, "a"), (4_000, "c")] {
        e.clock.0.store(at, Ordering::SeqCst);
        drop(e.recordings.start(new(s, 10)).await.unwrap());
        e.ended(s).await;
    }

    // Holes in the files: they take no space on the test's disk.
    for s in ["a", "b", "c", "d"] {
        std::fs::OpenOptions::new().write(true).open(file(s)).unwrap().set_len(600 << 20).unwrap();
    }

    assert_eq!(e.recordings.make_room().await.unwrap().removed, 0, "10 GB at first");
    let policy = RecordingPolicy { max_gb: 1, ..RecordingPolicy::default() };
    e.recordings.set_policy(policy).await.unwrap();
    let made = e.recordings.make_room().await.unwrap();
    assert_eq!((made.removed, made.bytes, made.ended_until), (3, 1800 << 20, Some(Timestamp(4_000))));
    assert_eq!(["a", "b", "c", "d"].map(|s| file(s).exists()), [false, false, false, true]);
    assert!(e.recordings.of(&["b".repeat(32)]).await.unwrap().is_empty());

    let entry = e.store.last_entry().await.unwrap().unwrap();
    assert_eq!((entry.action.as_str(), &entry.details["removed"]), ("terminal.recordings.removed", &3.into()));
    assert_eq!(e.recordings.make_room().await.unwrap().removed, 0);
    assert_eq!(e.store.last_entry().await.unwrap().unwrap().seq, entry.seq, "nothing removed, nothing said");
    drop(open);
}

#[tokio::test]
async fn room_is_made_from_the_oldest_until_it_fits() {
    let e = env().await;

    for (at, s) in [(2_000, "b"), (3_000, "a")] {
        e.clock.0.store(at, Ordering::SeqCst);
        drop(e.recordings.start(new(s, 10)).await.unwrap());
        e.ended(s).await;
        let file = e.recordings.folder.join(format!("{}.rec", s.repeat(32)));
        std::fs::OpenOptions::new().write(true).open(file).unwrap().set_len(600 << 20).unwrap();
    }

    let policy = RecordingPolicy { max_gb: 1, ..RecordingPolicy::default() };
    e.recordings.set_policy(policy).await.unwrap();
    assert_eq!(e.recordings.make_room().await.unwrap().removed, 1);
    assert!(e.recordings.of(&["b".repeat(32)]).await.unwrap().is_empty(), "it ended first");
    assert_eq!(e.recordings.of(&["a".repeat(32)]).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_setting_from_before_gets_the_usual_limit() {
    let e = env().await;
    let old = r#"{"record":"everywhere","keep_days":60,"required":true}"#;
    e.recordings
        .settings
        .put_setting(forge_core::terminal_recordings::RECORDING_SETTING, old, Timestamp(1))
        .await
        .unwrap();
    let policy = e.recordings.policy().await.unwrap();
    assert_eq!((policy.keep_days, policy.max_gb), (60, 10));

    for max_gb in [0, 10_001] {
        assert!(e.recordings.set_policy(RecordingPolicy { max_gb, ..policy }).await.is_err());
    }
}
