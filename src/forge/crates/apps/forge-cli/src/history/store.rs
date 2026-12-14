//! The history files: one JSON-lines file per UTC day in a per-user data
//! directory (owner-only), appended under an exclusive file lock so several
//! terminals can record at once, and pruned to [`RETENTION_DAYS`] and to a
//! total size cap ([`DEFAULT_MAX_TOTAL_BYTES`], `FORGE_HISTORY_MAX_MB`).

use std::collections::VecDeque;
use std::fs;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CliError, Exit, Result};

/// Days of history kept; older day files are deleted on each write.
pub const RETENTION_DAYS: i64 = 7;

const DAY_MS: i64 = 86_400_000;

/// Total size the day files may reach before the oldest are deleted.
pub const DEFAULT_MAX_TOTAL_BYTES: u64 = 100 * 1024 * 1024;

/// Environment variable that overrides the total size cap, in MiB.
pub const ENV_MAX_MB: &str = "FORGE_HISTORY_MAX_MB";

/// The total size cap: `FORGE_HISTORY_MAX_MB` when it is a positive number,
/// else [`DEFAULT_MAX_TOTAL_BYTES`].
fn max_total_bytes() -> u64 {
    std::env::var(ENV_MAX_MB)
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .filter(|mb| *mb > 0)
        .map_or(DEFAULT_MAX_TOTAL_BYTES, |mb| mb.saturating_mul(1024 * 1024))
}

/// One recorded `forge` invocation (already redacted).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    /// `<start ms>-<pid>`: unique per machine.
    pub id: String,
    /// Start time, epoch milliseconds.
    pub started_at: i64,
    pub duration_ms: u64,
    pub exit_code: i32,
    pub cwd: String,
    pub argv: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server: Option<String>,
    /// Captured stdout and stderr, interleaved as printed, colours removed.
    pub output: String,
    /// Bytes of output beyond the per-entry cap that were not kept.
    #[serde(default)]
    pub truncated_bytes: u64,
    pub version: String,
}

impl Entry {
    /// The command line as one string.
    #[must_use]
    pub fn command(&self) -> String {
        self.argv.join(" ")
    }
}

/// The history directory and its day files.
#[derive(Debug, Clone)]
pub struct Store {
    dir: PathBuf,
    max_total_bytes: u64,
}

impl Store {
    /// The store at `dir`.
    #[must_use]
    pub fn at(dir: PathBuf) -> Self {
        Self { dir, max_total_bytes: max_total_bytes() }
    }

    /// The same store with another total size cap.
    #[cfg(test)]
    #[must_use]
    pub fn with_max_total_bytes(mut self, max: u64) -> Self {
        self.max_total_bytes = max;
        self
    }

    /// The per-user store: `FORGE_HISTORY_DIR`, else the platform data dir.
    pub fn open() -> Result<Self> {
        Ok(Self::at(default_dir()?))
    }

    /// The directory.
    #[must_use]
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Appends `e` to the day file of `now_ms` and prunes old files. When
    /// today's file alone already fills the size cap the entry is dropped.
    pub fn append(&self, e: &Entry, now_ms: i64) -> Result<()> {
        ensure_private_dir(&self.dir)?;
        self.prune(now_ms)?;
        let path = self.dir.join(day_file(now_ms));
        let mut line = serde_json::to_vec(e).map_err(|x| CliError::new(Exit::General, x.to_string()))?;
        line.push(b'\n');

        let today = match fs::metadata(&path) {
            Ok(m) => m.len(),
            Err(x) if x.kind() == std::io::ErrorKind::NotFound => 0,
            Err(x) => return Err(x.into()),
        };

        if today.saturating_add(line.len() as u64) > self.max_total_bytes {
            return Err(CliError::new(
                Exit::General,
                format!("history is full for today (cap {} MiB, {ENV_MAX_MB})", self.max_total_bytes / (1024 * 1024)),
            ));
        }

        // Read access too: Windows refuses to lock (LockFileEx) a handle
        // opened for appending only.
        let mut opts = fs::OpenOptions::new();
        opts.create(true).read(true).append(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&path)?;

        // One writer at a time, so lines from concurrent terminals never interleave.
        f.lock()?;
        let written = f.write_all(&line);
        let unlocked = f.unlock();
        written?;
        unlocked?;

        Ok(())
    }

    /// Deletes day files older than the retention window, then the oldest
    /// files until the total fits the size cap (today's file is kept);
    /// returns how many were deleted.
    pub fn prune(&self, now_ms: i64) -> Result<usize> {
        let oldest = day_number(now_ms) - RETENTION_DAYS;
        let today = day_number(now_ms);
        let mut removed = 0;
        let mut kept = Vec::new();

        for (path, day) in self.day_files()? {
            if day < oldest {
                remove_if_present(&path)?;
                removed += 1;
            } else {
                let len = file_len(&path)?;
                kept.push((path, day, len));
            }
        }

        let mut total: u64 = kept.iter().map(|(_, _, len)| len).sum();

        for (path, day, len) in kept {
            if total <= self.max_total_bytes || day >= today {
                break;
            }

            remove_if_present(&path)?;
            total = total.saturating_sub(len);
            removed += 1;
        }

        Ok(removed)
    }

    /// Deletes every day file; returns how many.
    pub fn clear(&self) -> Result<usize> {
        let files = self.day_files()?;

        for (path, _) in &files {
            fs::remove_file(path)?;
        }

        Ok(files.len())
    }

    /// Every entry within the retention window, oldest first (in the order
    /// they were written).
    #[cfg(test)]
    pub fn load(&self, now_ms: i64) -> Result<Vec<Entry>> {
        self.load_matching(now_ms, |_| true, usize::MAX)
    }

    /// The newest `limit` entries that `keep` accepts, oldest first. Files
    /// are read line by line, so only those entries are held in memory, and
    /// files past the retention window are skipped (and pruned).
    pub fn load_matching(&self, now_ms: i64, keep: impl Fn(&Entry) -> bool, limit: usize) -> Result<Vec<Entry>> {
        let oldest = day_number(now_ms) - RETENTION_DAYS;
        let mut out = VecDeque::new();

        // A reader may not be able to delete (another user's dir, a read-only
        // mount); expired files are skipped below either way.
        let _ = self.prune(now_ms);

        for (path, day) in self.day_files()? {
            if day < oldest {
                continue;
            }

            let f = match fs::File::open(&path) {
                Ok(f) => f,
                Err(x) if x.kind() == std::io::ErrorKind::NotFound => continue,
                Err(x) => return Err(x.into()),
            };

            for line in BufReader::new(f).split(b'\n') {
                let line = line?;

                // A damaged line (a crash mid-write, a newer format) is skipped.
                let Some(e) = parse_line(&line) else { continue };

                if !keep(&e) {
                    continue;
                }

                if out.len() == limit {
                    out.pop_front();
                }

                if limit > 0 {
                    out.push_back(e);
                }
            }
        }

        Ok(out.into())
    }

    /// Day files with their day number, oldest first.
    fn day_files(&self) -> Result<Vec<(PathBuf, i64)>> {
        let rd = match fs::read_dir(&self.dir) {
            Ok(rd) => rd,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
            Err(e) => return Err(e.into()),
        };

        let mut files = Vec::new();

        for item in rd {
            let path = item?.path();
            let day = path.file_name().and_then(|n| n.to_str()).and_then(parse_day_file);

            if let Some(day) = day {
                files.push((path, day));
            }
        }

        files.sort_by_key(|(_, d)| *d);

        Ok(files)
    }
}

/// Reads entries appended since the last call (for `--tail` and the live page).
#[derive(Debug)]
pub struct Tailer {
    store: Store,
    offsets: std::collections::HashMap<PathBuf, Position>,
}

/// How far a file has been read, and which file that was.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Position {
    offset: u64,
    identity: Option<FileIdentity>,
}

/// What tells a recreated file (after `forge history clear`) from the old one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct FileIdentity {
    #[cfg(unix)]
    dev: u64,
    #[cfg(unix)]
    ino: u64,
    created: Option<std::time::SystemTime>,
}

fn identity_of(m: &fs::Metadata) -> Option<FileIdentity> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;

        Some(FileIdentity { dev: m.dev(), ino: m.ino(), created: m.created().ok() })
    }
    #[cfg(not(unix))]
    {
        m.created().ok().map(|c| FileIdentity { created: Some(c) })
    }
}

impl Tailer {
    /// Starts at the current end of every file, so only new entries follow.
    pub fn from_end(store: Store) -> Result<Self> {
        let mut offsets = std::collections::HashMap::new();

        for (path, _) in store.day_files()? {
            let m = fs::metadata(&path)?;
            offsets.insert(path.clone(), Position { offset: m.len(), identity: identity_of(&m) });
        }

        Ok(Self { store, offsets })
    }

    /// Entries completed since the last poll. A line still being written is
    /// left for the next poll. A file that shrank or was replaced (`forge
    /// history clear`, then a new command) is read again from the start.
    pub fn poll(&mut self) -> Result<Vec<Entry>> {
        let mut out = Vec::new();
        let files = self.store.day_files()?;

        // Forget files that are gone, so a recreated one starts at zero.
        self.offsets.retain(|p, _| files.iter().any(|(f, _)| f == p));

        for (path, _) in files {
            let mut f = match fs::File::open(&path) {
                Ok(f) => f,
                Err(x) if x.kind() == std::io::ErrorKind::NotFound => continue,
                Err(x) => return Err(x.into()),
            };

            let meta = f.metadata()?;
            let len = meta.len();
            let identity = identity_of(&meta);

            let from = match self.offsets.get(&path) {
                Some(p) if p.identity == identity && p.offset <= len => p.offset,
                _ => 0,
            };

            if len <= from {
                self.offsets.insert(path, Position { offset: from, identity });
                continue;
            }

            f.seek(SeekFrom::Start(from))?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            let complete = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
            out.extend(parse_lines(&buf[..complete]));
            self.offsets.insert(path, Position { offset: from + complete as u64, identity });
        }

        Ok(out)
    }
}

/// Parses JSON lines; a damaged line (a crash mid-write, a newer format) is
/// skipped so the rest of the history stays readable.
fn parse_lines(bytes: &[u8]) -> Vec<Entry> {
    bytes.split(|b| *b == b'\n').filter_map(parse_line).collect()
}

/// One JSON line, or `None` for an empty or damaged one.
fn parse_line(line: &[u8]) -> Option<Entry> {
    if line.is_empty() {
        return None;
    }

    serde_json::from_slice(line).ok()
}

fn file_len(path: &Path) -> Result<u64> {
    match fs::metadata(path) {
        Ok(m) => Ok(m.len()),
        Err(x) if x.kind() == std::io::ErrorKind::NotFound => Ok(0),
        Err(x) => Err(x.into()),
    }
}

/// Deletes `path`; another terminal pruning at once may have done so already.
fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(x) if x.kind() != std::io::ErrorKind::NotFound => Err(x.into()),
        _ => Ok(()),
    }
}

/// Days since the epoch (UTC) of `ms`.
fn day_number(ms: i64) -> i64 {
    ms.div_euclid(DAY_MS)
}

/// `YYYY-MM-DD.jsonl` (UTC) for `ms`.
fn day_file(ms: i64) -> String {
    let date = time::OffsetDateTime::UNIX_EPOCH + time::Duration::days(day_number(ms));

    format!("{:04}-{:02}-{:02}.jsonl", date.year(), u8::from(date.month()), date.day())
}

/// Day number of a `YYYY-MM-DD.jsonl` name.
fn parse_day_file(name: &str) -> Option<i64> {
    let stem = name.strip_suffix(".jsonl")?;
    let mut parts = stem.split('-');
    let y: i32 = parts.next()?.parse().ok()?;
    let m: u8 = parts.next()?.parse().ok()?;
    let d: u8 = parts.next()?.parse().ok()?;
    let month = time::Month::try_from(m).ok()?;
    let date = time::Date::from_calendar_date(y, month, d).ok()?;

    Some((date - time::Date::from_calendar_date(1970, time::Month::January, 1).ok()?).whole_days())
}

fn ensure_private_dir(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
    }

    Ok(())
}

/// `FORGE_HISTORY_DIR`, else `$XDG_DATA_HOME/forge/history` (default
/// `~/.local/share`), `%LOCALAPPDATA%\forge\history` or
/// `~/Library/Application Support/forge/history`.
fn default_dir() -> Result<PathBuf> {
    if let Some(d) = std::env::var_os("FORGE_HISTORY_DIR").filter(|d| !d.is_empty()) {
        return Ok(PathBuf::from(d));
    }

    let base = if cfg!(windows) {
        std::env::var_os("LOCALAPPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support"))
    } else {
        std::env::var_os("XDG_DATA_HOME")
            .filter(|x| !x.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".local/share")))
    };

    base.map(|b| b.join("forge").join("history"))
        .ok_or_else(|| CliError::new(Exit::General, "cannot find a data directory (set FORGE_HISTORY_DIR)"))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn entry(id: &str, started_at: i64, exit_code: i32, output: &str) -> Entry {
        Entry {
            id: id.to_owned(),
            started_at,
            duration_ms: 5,
            exit_code,
            cwd: "/tmp".into(),
            argv: vec!["forge".into(), "nodes".into(), "list".into()],
            context: None,
            server: None,
            output: output.to_owned(),
            truncated_bytes: 0,
            version: "test".into(),
        }
    }

    #[test]
    fn day_names_round_trip() {
        let ms = 1_764_633_600_000; // 2025-12-02T00:00:00Z
        assert_eq!(day_file(ms), "2025-12-02.jsonl");
        assert_eq!(parse_day_file("2025-12-02.jsonl"), Some(day_number(ms)));
        assert_eq!(parse_day_file("notes.txt"), None);
    }

    #[test]
    fn appends_reads_and_prunes() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = Store::at(tmp.path().join("history"));
        let now = 1_764_633_600_000;

        store.append(&entry("old", now - 9 * DAY_MS, 0, ""), now - 9 * DAY_MS).expect("old");
        store.append(&entry("edge", now - 7 * DAY_MS, 0, ""), now - 7 * DAY_MS).expect("edge");
        assert_eq!(store.load(now - 7 * DAY_MS).expect("load").len(), 2, "nothing pruned relative to its own day");

        store.append(&entry("new", now, 1, "boom"), now).expect("new");
        let ids: Vec<String> = store.load(now).expect("load").into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["edge", "new"], "files older than 7 days are pruned on write");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode(store.dir()), 0o700);
            assert_eq!(mode(&store.dir().join(day_file(now))), 0o600);
        }

        assert_eq!(store.clear().expect("clear"), 2);
        assert!(store.load(now).expect("load").is_empty());
    }

    #[test]
    fn concurrent_appends_keep_whole_lines() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = Store::at(tmp.path().to_path_buf());
        let now = 1_764_633_600_000;
        let big = "x".repeat(200_000);

        let handles: Vec<_> = (0..8)
            .map(|t| {
                let store = store.clone();
                let big = big.clone();
                std::thread::spawn(move || {
                    for i in 0..10 {
                        store.append(&entry(&format!("{t}-{i}"), now, 0, &big), now).expect("append");
                    }
                })
            })
            .collect();

        for h in handles {
            h.join().expect("thread");
        }

        let all = store.load(now).expect("load");
        assert_eq!(all.len(), 80, "every line parses: none interleaved");
        assert!(all.iter().all(|e| e.output.len() == 200_000));
    }

    #[test]
    fn tailer_returns_only_new_complete_entries() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = Store::at(tmp.path().to_path_buf());
        let now = 1_764_633_600_000;
        store.append(&entry("before", now, 0, ""), now).expect("append");

        let mut tail = Tailer::from_end(store.clone()).expect("tailer");
        assert!(tail.poll().expect("poll").is_empty());

        store.append(&entry("after", now, 0, ""), now).expect("append");
        let path = store.dir().join(day_file(now));
        let mut f = fs::OpenOptions::new().append(true).open(&path).expect("open");
        f.write_all(b"{\"partial\":").expect("partial");

        let got: Vec<String> = tail.poll().expect("poll").into_iter().map(|e| e.id).collect();
        assert_eq!(got, ["after"]);
        assert!(tail.poll().expect("poll").is_empty(), "a half-written line waits");
    }

    #[test]
    fn reads_skip_expired_files_and_keep_only_the_newest_matches() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = Store::at(tmp.path().to_path_buf());
        let now = 1_764_633_600_000;
        store.append(&entry("old", now - 9 * DAY_MS, 0, ""), now - 9 * DAY_MS).expect("old");

        for i in 0..5 {
            store.append(&entry(&format!("n{i}"), now, i % 2, ""), now).expect("append");
        }

        let ids: Vec<String> = store.load(now).expect("load").into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["n0", "n1", "n2", "n3", "n4"], "expired files are not read");
        assert!(!store.dir().join(day_file(now - 9 * DAY_MS)).exists(), "and pruned on read");

        let failed: Vec<String> =
            store.load_matching(now, |e| e.exit_code != 0, 1).expect("load").into_iter().map(|e| e.id).collect();
        assert_eq!(failed, ["n3"], "the newest match within the limit");
    }

    #[test]
    fn total_size_cap_drops_the_oldest_days() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = Store::at(tmp.path().to_path_buf()).with_max_total_bytes(3_000);
        let now = 1_764_633_600_000;
        let body = "x".repeat(1_000);

        for d in (1..=3).rev() {
            store.append(&entry(&format!("d{d}"), now - d * DAY_MS, 0, &body), now - d * DAY_MS).expect("append");
        }

        store.append(&entry("today", now, 0, &body), now).expect("append");
        let ids: Vec<String> = store.load(now).expect("load").into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["d1", "today"], "oldest days go first until the total fits");

        assert!(store.append(&entry("big", now, 0, &"y".repeat(5_000)), now).is_err(), "today's file is capped too");
    }

    #[test]
    fn tailer_follows_a_file_recreated_after_clear() {
        let tmp = tempfile::tempdir().expect("tempdir");
        let store = Store::at(tmp.path().to_path_buf());
        let now = 1_764_633_600_000;
        store.append(&entry("a", now, 0, "long output before the clear"), now).expect("append");
        store.append(&entry("b", now, 0, "long output before the clear"), now).expect("append");

        let mut tail = Tailer::from_end(store.clone()).expect("tailer");
        store.clear().expect("clear");
        assert!(tail.poll().expect("poll").is_empty());

        store.append(&entry("c", now, 0, ""), now).expect("append");
        let got: Vec<String> = tail.poll().expect("poll").into_iter().map(|e| e.id).collect();
        assert_eq!(got, ["c"], "the new, shorter file is read from its start");
    }
}
