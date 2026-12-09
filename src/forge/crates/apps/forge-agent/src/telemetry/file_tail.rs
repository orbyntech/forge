//! Log files of services (issue 5): the root helper tails the files a
//! deployed service lists in `log_files`, but only those inside the
//! service's own folder or one of its bind-mount sources (resolved, so a
//! link can't lead elsewhere). Lines go into the container telemetry
//! buffer under the id `file:<hash>` with the service's `forge.app` label;
//! the worker marks them `file`.
//!
//! Positions (device, inode, offset) are saved in the helper's state
//! folder, so a restart resumes where it was. A file seen for the first
//! time when tailing starts is read from its end; one that appears later
//! (a rotation's new file) from its start. A changed inode or a shorter
//! file (copytruncate) starts again from the top.

use std::collections::{BTreeMap, HashMap};
use std::io::{Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use forge_catalog::AppSpec;
use serde::{Deserialize, Serialize};

use crate::telemetry::container_telemetry::{Labels, Line, LogApps, Meta, Stream};

/// Where deployed service specs live on the node.
const SPECS_DIR: &str = "/etc/forge/apps";
/// The positions file in the helper's state folder.
const POSITIONS_FILE: &str = "file-positions.json";
/// How often files are read for new lines.
const POLL: Duration = Duration::from_secs(1);
/// How often patterns are expanded again (new and rotated files).
const RESCAN_EVERY: u32 = 15;
/// Most bytes read from one file per poll.
const MAX_READ: usize = 1024 * 1024;
/// A line longer than this is cut and sent.
const MAX_LINE: usize = forge_core::node_logs::MAX_MESSAGE_BYTES;
/// Most files followed on a node.
const MAX_FILES: usize = 256;
/// The id prefix that marks a file line in the container pipeline.
pub const FILE_PREFIX: &str = forge_core::logs::FILE_PREFIX;

/// One followed file's position.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Position {
    pub dev: u64,
    pub ino: u64,
    pub offset: u64,
}

/// A file to follow and the service it belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: PathBuf,
    /// `<environment>/<name>`.
    pub app: String,
    /// The service's resolved roots: every read checks the opened file
    /// against them again.
    pub roots: Vec<PathBuf>,
}

/// Whether `name` matches a pattern with `*` (any run) and `?` (one char).
#[must_use]
pub fn matches(pattern: &str, name: &str) -> bool {
    let (p, n): (Vec<char>, Vec<char>) = (pattern.chars().collect(), name.chars().collect());
    let (mut i, mut j, mut star, mut back) = (0, 0, None, 0);

    while j < n.len() {
        if i < p.len() && (p[i] == '?' || p[i] == n[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some(i);
            back = j;
            i += 1;
        } else if let Some(s) = star {
            i = s + 1;
            back += 1;
            j = back;
        } else {
            return false;
        }
    }

    p[i..].iter().all(|c| *c == '*')
}

/// The files `spec`'s patterns name today, kept only when they resolve
/// inside one of the service's roots.
#[must_use]
pub fn targets_of(spec: &AppSpec) -> Vec<Target> {
    let roots: Vec<PathBuf> = spec.log_file_roots().iter().filter_map(|r| std::fs::canonicalize(r).ok()).collect();
    let app = format!("{}/{}", spec.environment, spec.name);
    let mut out = Vec::new();

    for pattern in &spec.log_files {
        let Some((dir, file)) = pattern.rsplit_once('/') else { continue };
        let Ok(entries) = std::fs::read_dir(if dir.is_empty() { "/" } else { dir }) else { continue };

        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();

            if !matches(file, &name) {
                continue;
            }

            // Resolved, so neither the folder nor the file can be a link out.
            let Ok(real) = std::fs::canonicalize(e.path()) else { continue };

            if real.is_file() && roots.iter().any(|r| real.starts_with(r)) {
                out.push(Target { path: real, app: app.clone(), roots: roots.clone() });
            }
        }
    }

    out
}

/// The files of every deployed service marked for log collection.
fn all_targets(apps: &LogApps) -> Vec<Target> {
    let mut out = Vec::new();
    let Ok(envs) = std::fs::read_dir(SPECS_DIR) else { return out };

    for env in envs.flatten() {
        let Ok(files) = std::fs::read_dir(env.path()) else { continue };

        for f in files.flatten().filter(|f| f.path().extension().is_some_and(|e| e == "json")) {
            let Ok(text) = std::fs::read_to_string(f.path()) else { continue };

            if let Ok(spec) = serde_json::from_str::<AppSpec>(&text) {
                out.extend(
                    targets_of(&spec)
                        .into_iter()
                        .filter(|t| crate::telemetry::container_telemetry::logs_wanted(&t.app, apps)),
                );
            }
        }
    }

    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out.truncate(MAX_FILES);

    out
}

/// A short, stable id for a file (within the 64-byte container id).
fn file_id(path: &Path) -> String {
    let digest = forge_secrets::crypto::sha256_hex(path.to_string_lossy().as_bytes());

    format!("{FILE_PREFIX}{}", &digest[..16])
}

/// The state of one followed file between polls.
#[derive(Debug, Default)]
struct Follow {
    pos: Position,
    /// A line still waiting for its newline.
    partial: Vec<u8>,
}

/// Opens `path` for reading only if it is a regular file with one link
/// inside one of `roots`, without ever following a link or opening a device
/// or FIFO (security review of #69): it is first opened with `O_PATH`
/// beneath its root (`openat2`, no symlinks, no magic links), checked with
/// `fstat`, and only then that same inode is reopened for reading.
#[cfg(target_os = "linux")]
fn open_regular(path: &Path, roots: &[PathBuf]) -> std::io::Result<std::fs::File> {
    use std::os::fd::AsRawFd as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    use rustix::fs::{Mode, OFlags, ResolveFlags};

    let refused = |why: &str| std::io::Error::new(std::io::ErrorKind::PermissionDenied, why.to_owned());
    let root = roots.iter().find(|r| path.starts_with(r)).ok_or_else(|| refused("outside the service's folders"))?;
    let rel = path.strip_prefix(root).map_err(|_| refused("outside the service's folders"))?;
    let dir =
        rustix::fs::open(root, OFlags::PATH | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty())?;
    let resolve = ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS | ResolveFlags::NO_MAGICLINKS;
    let handle =
        rustix::fs::openat2(&dir, rel, OFlags::PATH | OFlags::NOFOLLOW | OFlags::CLOEXEC, Mode::empty(), resolve)
            .map_err(|e| {
                if e == rustix::io::Errno::NOSYS {
                    std::io::Error::from(std::io::ErrorKind::Unsupported)
                } else {
                    e.into()
                }
            })?;
    let st = rustix::fs::fstat(&handle)?;

    if rustix::fs::FileType::from_raw_mode(st.st_mode) != rustix::fs::FileType::RegularFile || st.st_nlink != 1 {
        return Err(refused("not a regular file with one link"));
    }

    // The same inode, now for reading; non-blocking just in case.
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc_flags())
        .open(format!("/proc/self/fd/{}", handle.as_raw_fd()))?;
    let again = file.metadata()?;

    if again.dev() != st.st_dev as u64 || again.ino() != st.st_ino as u64 {
        return Err(refused("the file changed while it was opened"));
    }

    Ok(file)
}

/// `O_NONBLOCK | O_NOCTTY` for the reopen.
#[cfg(target_os = "linux")]
fn libc_flags() -> i32 {
    (rustix::fs::OFlags::NONBLOCK | rustix::fs::OFlags::NOCTTY).bits() as i32
}

/// Other Unix systems have no `openat2`: log files are not read there.
#[cfg(not(target_os = "linux"))]
fn open_regular(_path: &Path, _roots: &[PathBuf]) -> std::io::Result<std::fs::File> {
    Err(std::io::Error::from(std::io::ErrorKind::Unsupported))
}

/// Reads what `path` gained since `f.pos`; complete lines are returned.
/// A new inode or a shorter file starts from the top. See [`open_regular`]
/// for how the file is opened.
fn read_new(path: &Path, roots: &[PathBuf], f: &mut Follow) -> std::io::Result<Vec<String>> {
    let mut file = open_regular(path, roots)?;
    let meta = file.metadata()?;

    if meta.dev() != f.pos.dev || meta.ino() != f.pos.ino || meta.len() < f.pos.offset {
        f.pos = Position { dev: meta.dev(), ino: meta.ino(), offset: 0 };
        f.partial.clear();
    }

    if meta.len() == f.pos.offset {
        return Ok(Vec::new());
    }

    file.seek(SeekFrom::Start(f.pos.offset))?;
    let mut buf = Vec::new();
    file.take(MAX_READ as u64).read_to_end(&mut buf)?;
    f.pos.offset += buf.len() as u64;
    f.partial.extend_from_slice(&buf);

    let mut lines = Vec::new();

    while let Some(i) = f.partial.iter().position(|b| *b == b'\n') {
        let line: Vec<u8> = f.partial.drain(..=i).collect();
        lines.push(String::from_utf8_lossy(&line[..line.len() - 1]).trim_end_matches('\r').to_owned());
    }

    // A runaway line without a newline is sent cut, not kept forever.
    if f.partial.len() > MAX_LINE {
        lines.push(String::from_utf8_lossy(&f.partial[..MAX_LINE]).into_owned());
        f.partial.clear();
    }

    Ok(lines)
}

fn load_positions(dir: &Path) -> BTreeMap<PathBuf, Position> {
    std::fs::read(dir.join(POSITIONS_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

fn save_positions(dir: &Path, follows: &HashMap<PathBuf, (Target, Follow)>) {
    let map: BTreeMap<&PathBuf, Position> = follows.iter().map(|(p, (_, f))| (p, f.pos)).collect();

    let Ok(data) = serde_json::to_vec(&map) else { return };
    let tmp = dir.join(format!("{POSITIONS_FILE}.tmp"));

    if std::fs::write(&tmp, data).and_then(|()| std::fs::rename(&tmp, dir.join(POSITIONS_FILE))).is_err() {
        eprintln!("forge-agent-helper: saving log file positions failed");
    }
}

/// Follows the services' log files until aborted. `dir` is the helper's
/// root-only state folder; `push` takes each line. The file reads run on
/// a blocking thread, which stops within a poll once this future is dropped.
pub async fn run(dir: PathBuf, apps: LogApps, push: impl Fn(Line) + Send + Sync + 'static) {
    /// Tells the thread to stop when the future goes away (abort included).
    struct Stop(Arc<AtomicBool>);

    impl Drop for Stop {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Relaxed);
        }
    }

    let stop = Stop(Arc::new(AtomicBool::new(false)));
    let flag = stop.0.clone();
    let _ = tokio::task::spawn_blocking(move || follow_all(&dir, &apps, &push, &flag)).await;
    drop(stop);
}

/// The polling loop (blocking).
fn follow_all(dir: &Path, apps: &LogApps, push: &impl Fn(Line), stop: &AtomicBool) {
    let saved = load_positions(dir);
    let mut follows: HashMap<PathBuf, (Target, Follow)> = HashMap::new();
    let mut first_scan = true;
    let mut tick: u32 = 0;
    let mut warned = false;

    while !stop.load(Ordering::Relaxed) {
        if tick.is_multiple_of(RESCAN_EVERY) {
            rescan(&mut follows, all_targets(apps), &saved, first_scan);
            first_scan = false;
            save_positions(dir, &follows);
        }

        tick = tick.wrapping_add(1);

        for (path, (target, f)) in &mut follows {
            // A file gone (rotated away or deleted) is dropped or replaced by the next scan.
            match read_new(path, &target.roots, f) {
                Ok(lines) => {
                    for line in lines {
                        push(line_for(path, target, line));
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::Unsupported && !warned => {
                    eprintln!(
                        "forge-agent-helper: log files are not read: this kernel has no openat2 (Linux 5.6 or later)"
                    );
                    warned = true;
                }
                Err(_) => {}
            }
        }

        std::thread::sleep(POLL);
    }

    save_positions(dir, &follows);
}

/// Keeps the follows of files still listed, adds new ones (from the saved
/// position, else from the end on the first scan, else from the start).
fn rescan(
    follows: &mut HashMap<PathBuf, (Target, Follow)>,
    targets: Vec<Target>,
    saved: &BTreeMap<PathBuf, Position>,
    first_scan: bool,
) {
    let listed: std::collections::HashSet<PathBuf> = targets.iter().map(|t| t.path.clone()).collect();
    follows.retain(|p, _| listed.contains(p));

    for t in targets {
        if follows.contains_key(&t.path) {
            continue;
        }

        let meta = std::fs::metadata(&t.path).ok();
        let here = meta.as_ref().map(|m| (m.dev(), m.ino(), m.len()));

        let pos = match (saved.get(&t.path), here) {
            (Some(p), Some((dev, ino, _))) if p.dev == dev && p.ino == ino => *p,
            (_, Some((dev, ino, len))) if first_scan => Position { dev, ino, offset: len },
            (_, Some((dev, ino, _))) => Position { dev, ino, offset: 0 },
            _ => continue,
        };

        follows.insert(t.path.clone(), (t, Follow { pos, partial: Vec::new() }));
    }
}

fn line_for(path: &Path, target: &Target, line: String) -> Line {
    let now_ns = crate::telemetry::log_listener::now_ms().saturating_mul(1_000_000);

    Line {
        container: Meta {
            id: file_id(path),
            name: path.to_string_lossy().into_owned(),
            image: String::new(),
            labels: Labels { forge_app: target.app.clone(), ..Labels::default() },
        },
        stream: Stream::Stdout,
        ts_ns: now_ns,
        line,
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;

    use super::*;

    #[test]
    fn patterns_match_file_names() {
        assert!(matches("*.log", "app.log"));
        assert!(matches("app-?.log", "app-1.log"));
        assert!(matches("app*", "app.log.1"));
        assert!(!matches("*.log", "app.log.1"));
        assert!(!matches("app-?.log", "app-12.log"));
        assert!(matches("exact.txt", "exact.txt"));
    }

    #[test]
    fn only_files_inside_the_services_roots_are_followed() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("data");
        let outside = dir.path().join("outside");
        std::fs::create_dir_all(data.join("logs")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(data.join("logs/app.log"), "x\n").unwrap();
        std::fs::write(outside.join("secret.log"), "s\n").unwrap();
        std::os::unix::fs::symlink(outside.join("secret.log"), data.join("logs/link.log")).unwrap();

        let spec: AppSpec = serde_json::from_value(serde_json::json!({
            "environment": "prod", "name": "api", "runtime": "container", "image": "x",
            "volumes": [format!("{}:/data", data.display())],
            "log_files": [format!("{}/logs/*.log", data.display()), format!("{}/*.log", outside.display())],
        }))
        .unwrap();
        let t = targets_of(&spec);

        assert_eq!(t.len(), 1, "{t:?}");
        assert!(t[0].path.ends_with("logs/app.log"));
        assert_eq!(t[0].app, "prod/api");
    }

    #[test]
    fn reading_follows_appends_rotation_and_truncation() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("app.log");
        std::fs::write(&path, "old\n").unwrap();
        let mut f = Follow::default();
        let roots = vec![std::fs::canonicalize(dir.path()).unwrap()];
        let read = |f: &mut Follow| read_new(&path, &roots, f).unwrap();

        assert_eq!(read(&mut f), ["old"], "a new inode starts from the top");
        let mut w = std::fs::OpenOptions::new().append(true).open(&path).unwrap();
        w.write_all(b"one\ntw").unwrap();
        assert_eq!(read(&mut f), ["one"], "the partial line waits");
        w.write_all(b"o\n").unwrap();
        assert_eq!(read(&mut f), ["two"]);

        // copytruncate: the file shrinks, so reading starts again.
        std::fs::write(&path, "fresh\n").unwrap();
        assert_eq!(read(&mut f), ["fresh"]);

        // Rotation: a new file under the same name.
        std::fs::rename(&path, dir.path().join("app.log.1")).unwrap();
        std::fs::write(&path, "rotated\n").unwrap();
        assert_eq!(read(&mut f), ["rotated"]);
    }

    /// Security review of #69: a FIFO, a device link or a hard link to a file
    /// elsewhere is never opened for reading.
    #[test]
    fn only_regular_files_with_one_link_are_read() {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let roots = vec![root.clone()];
        let fifo = root.join("app.log");
        rustix::fs::mknodat(
            rustix::fs::CWD,
            &fifo,
            rustix::fs::FileType::Fifo,
            rustix::fs::Mode::from_raw_mode(0o600),
            0,
        )
        .unwrap();
        let mut f = Follow::default();
        assert!(read_new(&fifo, &roots, &mut f).is_err(), "a FIFO is refused without blocking");

        let other = root.join("elsewhere.txt");
        std::fs::write(&other, "x\n").unwrap();
        let hard = root.join("hard.log");
        std::fs::hard_link(&other, &hard).unwrap();
        assert!(read_new(&hard, &roots, &mut f).is_err(), "a second link is refused");

        let dev = root.join("dev.log");
        std::os::unix::fs::symlink("/dev/null", &dev).unwrap();
        assert!(read_new(&dev, &roots, &mut f).is_err(), "a link is never followed");
    }

    /// Found in review: between scans, a folder in the path swapped for a
    /// link must not let the helper read a file elsewhere.
    #[test]
    fn a_folder_swapped_for_a_link_is_not_read() {
        let dir = tempfile::tempdir().unwrap();
        let (logs, outside) = (dir.path().join("svc/logs"), dir.path().join("outside"));
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(logs.join("app.log"), "mine\n").unwrap();
        std::fs::write(outside.join("app.log"), "secret\n").unwrap();
        let roots = vec![std::fs::canonicalize(dir.path().join("svc")).unwrap()];
        let path = std::fs::canonicalize(logs.join("app.log")).unwrap();
        let mut f = Follow::default();
        assert_eq!(read_new(&path, &roots, &mut f).unwrap(), ["mine"]);

        std::fs::remove_dir_all(&logs).unwrap();
        std::os::unix::fs::symlink(&outside, &logs).unwrap();
        assert!(read_new(&path, &roots, &mut f).is_err(), "the opened file is outside the roots");
    }

    #[test]
    fn the_first_scan_starts_at_the_end_and_later_files_at_the_start() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (dir.path().join("a.log"), dir.path().join("b.log"));
        std::fs::write(&a, "history\n").unwrap();
        let t = |p: &Path| Target { path: p.to_path_buf(), app: "prod/api".into(), roots: vec![] };
        let mut follows = HashMap::new();

        rescan(&mut follows, vec![t(&a)], &BTreeMap::new(), true);
        assert_eq!(follows[&a].1.pos.offset, 8, "existing history is skipped");

        std::fs::write(&b, "new\n").unwrap();
        rescan(&mut follows, vec![t(&a), t(&b)], &BTreeMap::new(), false);
        assert_eq!(follows[&b].1.pos.offset, 0, "a file that appears later is read whole");

        rescan(&mut follows, vec![t(&b)], &BTreeMap::new(), false);
        assert!(!follows.contains_key(&a), "an unlisted file is dropped");
    }
}
