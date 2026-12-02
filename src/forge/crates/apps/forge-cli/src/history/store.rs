//! The history files: one JSON-lines file per UTC day in a per-user data
//! directory (owner-only), appended under an exclusive file lock so several
//! terminals can record at once, and pruned to [`RETENTION_DAYS`].

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::error::{CliError, Exit, Result};

/// Days of history kept; older day files are deleted on each write.
pub const RETENTION_DAYS: i64 = 7;

const DAY_MS: i64 = 86_400_000;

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
}

impl Store {
    /// The store at `dir`.
    #[must_use]
    pub fn at(dir: PathBuf) -> Self {
        Self { dir }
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

    /// Appends `e` to the day file of `now_ms` and prunes old files.
    pub fn append(&self, e: &Entry, now_ms: i64) -> Result<()> {
        ensure_private_dir(&self.dir)?;
        let path = self.dir.join(day_file(now_ms));
        let mut line = serde_json::to_vec(e).map_err(|x| CliError::new(Exit::General, x.to_string()))?;
        line.push(b'\n');

        let mut opts = fs::OpenOptions::new();
        opts.create(true).append(true);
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

        self.prune(now_ms)?;

        Ok(())
    }

    /// Deletes day files older than the retention window; returns how many.
    pub fn prune(&self, now_ms: i64) -> Result<usize> {
        let oldest = day_number(now_ms) - RETENTION_DAYS;
        let mut removed = 0;

        for (path, day) in self.day_files()? {
            if day < oldest {
                fs::remove_file(&path)?;
                removed += 1;
            }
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

    /// Every entry, oldest first (in the order they were written).
    pub fn load(&self) -> Result<Vec<Entry>> {
        let mut out = Vec::new();

        for (path, _) in self.day_files()? {
            out.extend(parse_lines(&fs::read(&path)?));
        }

        Ok(out)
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
    offsets: std::collections::HashMap<PathBuf, u64>,
}

impl Tailer {
    /// Starts at the current end of every file, so only new entries follow.
    pub fn from_end(store: Store) -> Result<Self> {
        let mut offsets = std::collections::HashMap::new();

        for (path, _) in store.day_files()? {
            offsets.insert(path.clone(), fs::metadata(&path)?.len());
        }

        Ok(Self { store, offsets })
    }

    /// Entries completed since the last poll. A line still being written is
    /// left for the next poll.
    pub fn poll(&mut self) -> Result<Vec<Entry>> {
        let mut out = Vec::new();

        for (path, _) in self.store.day_files()? {
            let from = self.offsets.get(&path).copied().unwrap_or(0);
            let mut f = fs::File::open(&path)?;
            let len = f.metadata()?.len();

            if len <= from {
                continue;
            }

            f.seek(SeekFrom::Start(from))?;
            let mut buf = Vec::new();
            f.read_to_end(&mut buf)?;
            let complete = buf.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
            out.extend(parse_lines(&buf[..complete]));
            self.offsets.insert(path, from + complete as u64);
        }

        Ok(out)
    }
}

/// Parses JSON lines; a damaged line (a crash mid-write, a newer format) is
/// skipped so the rest of the history stays readable.
fn parse_lines(bytes: &[u8]) -> Vec<Entry> {
    bytes.split(|b| *b == b'\n').filter(|l| !l.is_empty()).filter_map(|l| serde_json::from_slice(l).ok()).collect()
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
        assert_eq!(store.load().expect("load").len(), 2, "nothing pruned relative to its own day");

        store.append(&entry("new", now, 1, "boom"), now).expect("new");
        let ids: Vec<String> = store.load().expect("load").into_iter().map(|e| e.id).collect();
        assert_eq!(ids, ["edge", "new"], "files older than 7 days are pruned on write");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = |p: &Path| fs::metadata(p).expect("meta").permissions().mode() & 0o777;
            assert_eq!(mode(store.dir()), 0o700);
            assert_eq!(mode(&store.dir().join(day_file(now))), 0o600);
        }

        assert_eq!(store.clear().expect("clear"), 2);
        assert!(store.load().expect("load").is_empty());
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

        let all = store.load().expect("load");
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
}
