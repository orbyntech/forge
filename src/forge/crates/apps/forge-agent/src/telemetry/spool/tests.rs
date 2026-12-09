use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use forge_core::spool::{FileHeader, FileName, Row};
use forge_proto::messages::SpoolTuning;

use super::*;

#[derive(Debug, Default)]
struct FakeDisk {
    full: AtomicBool,
}
impl FreeDisk for FakeDisk {
    fn free(&self, _dir: &Path) -> Option<u64> {
        Some(if self.full.load(Ordering::Relaxed) { 0 } else { u64::MAX })
    }
}

const NOW: i64 = 1_700_000_000_000;

fn limits() -> Limits {
    Limits { max_bytes: 64 * 1024, seal_bytes: 4 * 1024, min_free_bytes: 1, ..Limits::default() }
}

fn open(dir: &Path, l: Limits, disk: Arc<FakeDisk>) -> (Spool, Recovery) {
    Spool::open(dir, uuid::Uuid::nil(), l, disk, NOW).unwrap()
}

fn names(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> =
        fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).collect();
    v.sort();

    v
}

/// Reads a sealed file the way the worker does.
pub(crate) fn read(path: &Path) -> (FileHeader, Vec<Row>) {
    let mut text = String::new();
    zstd::stream::read::Decoder::new(File::open(path).unwrap()).unwrap().read_to_string(&mut text).unwrap();
    let mut lines = text.lines();
    let header = serde_json::from_str(lines.next().unwrap()).unwrap();

    (header, lines.map(|l| serde_json::from_str(l).unwrap()).collect())
}

#[test]
fn rows_are_sealed_by_age_into_a_readable_file_and_deleted_on_ack() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = open(dir.path(), limits(), Arc::default());
    s.append_app_log("ab", "{\"@mt\":\"a \\\"b\\\"\"}\n{\"@mt\":\"c\"}", NOW).unwrap();
    s.tick(NOW + 1_000).unwrap();
    assert!(s.oldest().is_none(), "not sealed before its age");
    s.tick(NOW + 10_000).unwrap();
    let f = s.oldest().unwrap();
    assert!(f.path.to_str().unwrap().ends_with(".ndjson.zst.ready"));
    let (h, rows) = read(&f.path);
    assert_eq!((h.v, h.counts.log, h.created), (1, 1, NOW));
    assert_eq!(rows, vec![app_log_row("ab", "{\"@mt\":\"a \\\"b\\\"\"}\n{\"@mt\":\"c\"}", NOW)]);
    s.ack(&f.stem).unwrap();
    assert!(names(dir.path()).is_empty(), "nothing left after the ack");
    let st = s.status(NOW);
    assert_eq!((st.files, st.bytes, st.uploaded_files), (0, 0, 1));
}

#[test]
fn size_seals_and_the_cap_drops_the_oldest_file() {
    let dir = tempfile::tempdir().unwrap();
    let l = Limits { level: 1, ..limits() };
    let (s, _) = open(dir.path(), l, Arc::default());

    // Incompressible bodies so the files are near their raw size.
    let mut seed = 1u64;
    let mut body = || {
        (0..3_000)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                char::from(b'a' + u8::try_from(seed >> 59).unwrap())
            })
            .collect::<String>()
    };

    for i in 0..200 {
        s.append_app_log("k", &body(), NOW + i).unwrap();
    }

    let st = s.status(NOW);
    assert!(st.files > 1, "sealed by size");
    assert!(st.bytes <= l.max_bytes, "{} over the cap", st.bytes);
    assert!(st.dropped_files > 0, "the oldest files were dropped and counted");
    assert_eq!(st.files as usize, names(dir.path()).len());
    assert!(s.buffered() as u64 <= l.seal_bytes);
}

#[test]
fn listener_is_refused_at_the_cap_and_below_the_disk_floor() {
    let dir = tempfile::tempdir().unwrap();
    let disk = Arc::new(FakeDisk::default());
    let (s, _) = open(dir.path(), Limits { max_bytes: 16 * 1024 * 1024, ..limits() }, disk.clone());
    assert_eq!(s.accepting(), Ok(()));
    disk.full.store(true, Ordering::Relaxed);
    assert_eq!(s.accepting(), Err(SpoolError::DiskLow));

    // A full disk drops what was buffered instead of writing it.
    s.append_app_log("k", "x", NOW).unwrap();
    assert_eq!(s.seal(NOW), Err(SpoolError::DiskLow));
    assert!(names(dir.path()).is_empty(), "nothing written to a full disk");
    assert_eq!(s.status(NOW).dropped_files, 1);
    disk.full.store(false, Ordering::Relaxed);
    s.append_app_log("k", "y", NOW).unwrap();
    s.set_limits(Limits { max_bytes: 1, ..limits() });
    assert_eq!(s.accepting(), Err(SpoolError::Full));
}

#[test]
fn restart_recovers_every_stage() {
    let dir = tempfile::tempdir().unwrap();
    let node = uuid::Uuid::nil();
    let (s, _) = open(dir.path(), limits(), Arc::default());
    s.append(&app_log_row("k", "a", NOW), NOW).unwrap();
    s.seal(NOW).unwrap();
    s.append(&app_log_row("k", "b", NOW), NOW).unwrap();
    s.seal(NOW).unwrap();

    let (a, b) = {
        let i = s.lock();
        (i.ready[0].clone(), i.ready[1].clone())
    };

    // Lines still in the buffer at a crash are lost: they were never on disk.
    s.append(&app_log_row("k", "lost", NOW), NOW).unwrap();
    drop(s);

    // A crash while writing (tmp), between ack-rename and delete (acked),
    // and an old file past its age.
    let tmp = FileName::new(node).stem();
    fs::write(dir.path().join(file_name(&tmp, TMP)), b"partial").unwrap();
    fs::rename(&a.path, dir.path().join(file_name(&a.stem, ACKED))).unwrap();
    let old = format!("{node}-{:012x}{}", NOW - 4 * 86_400_000, "0".repeat(20));
    fs::write(dir.path().join(file_name(&old, READY)), b"old").unwrap();
    fs::write(dir.path().join("unrelated.txt"), b"kept").unwrap();
    let (s, rec) = open(dir.path(), limits(), Arc::default());
    assert_eq!(rec, Recovery { tmp_removed: 1, acked_removed: 1, ready: 1, dropped: 1 });
    assert_eq!(s.oldest().map(|f| f.stem), Some(b.stem.clone()), "the sent-but-unacked file is sent again");
    assert_eq!(read(&b.path).1, vec![app_log_row("k", "b", NOW)]);
    s.ack(&b.stem).unwrap();
    assert_eq!(names(dir.path()), vec!["unrelated.txt".to_owned()]);
    let st = s.status(NOW);
    assert_eq!((st.files, st.bytes), (0, 0));
}

#[test]
fn max_age_drops_waiting_files_while_running() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = open(dir.path(), Limits { max_age_ms: 60_000, ..limits() }, Arc::default());
    s.append(&app_log_row("k", "a", NOW), NOW).unwrap();
    s.seal(NOW).unwrap();
    let created = s.oldest().unwrap().created_ms;
    s.tick(created + 30_000).unwrap();
    assert_eq!(s.status(created).files, 1);
    s.tick(created + 61_000).unwrap();
    let st = s.status(created);
    assert_eq!((st.files, st.dropped_files), (0, 1));
    assert!(names(dir.path()).is_empty());
}

#[test]
fn rows_of_every_kind_round_trip_and_tuning_is_clamped() {
    let dir = tempfile::tempdir().unwrap();
    let (s, _) = open(dir.path(), limits(), Arc::default());
    let mut b = forge_core::analytics::MinuteBucket::new(0);
    b.add(&forge_core::analytics::NodeSample { cpu: 10.0, ..Default::default() });
    let row = Row::NodeMinute(b.close());
    s.append(&row, NOW).unwrap();
    s.seal(NOW).unwrap();
    let (h, rows) = read(&s.oldest().unwrap().path);
    assert_eq!((h.counts.node_minute, rows), (1, vec![row]));
    let l = Limits::from_tuning(&SpoolTuning { zstd_level: 19, max_bytes: 1, seal_secs: 0, ..Default::default() });
    assert_eq!((l.level, l.max_bytes, l.seal_ms), (3, 16 * MIB, 10_000));
}
