//! Recordings over a real store and real files.
#![allow(clippy::unwrap_used, reason = "integration tests: unwrap is fine in test code (CLAUDE.md)")]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use forge_command_log::recordings::{NewRecording, Recordings};
use forge_core::remote::TermSize;
use forge_core::terminal_recordings::{RecordingCut, TerminalRecording};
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
    _dir: tempfile::TempDir,
}

async fn env() -> Env {
    let dir = tempfile::tempdir().unwrap();
    let store = Arc::new(Store::open_sqlite(&dir.path().join("forge.db")).await.unwrap());
    let clock = Arc::new(At(AtomicI64::new(1_000)));
    let recordings = common::recordings(store, dir.path(), clock.clone());

    Env { recordings, clock, _dir: dir }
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
