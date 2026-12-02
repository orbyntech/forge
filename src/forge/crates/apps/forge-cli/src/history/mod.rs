//! Local command history (`forge history`): every `forge` invocation on this
//! machine is recorded with its time, directory, redacted argv, exit code,
//! duration, context and server, and its captured output. Stored per user
//! for seven days, never sent anywhere (D-202).

pub mod capture;
mod filter;
mod html;
mod redact;
mod serve;
mod store;

use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use serde_json::{Value, json};

use crate::Global;
use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use filter::Filter;
use store::{Entry, Store, Tailer};

/// Environment variable that turns recording off (`off`, `0`, `false`, `no`).
pub const ENV_SWITCH: &str = "FORGE_HISTORY";

/// How often `--tail` looks for new entries.
const TAIL_EVERY: Duration = Duration::from_millis(500);

/// Entries `forge history` lists by default.
const DEFAULT_LIMIT: usize = 50;

#[derive(Args, Debug)]
#[command(args_conflicts_with_subcommands = true)]
pub struct HistoryArgs {
    #[command(subcommand)]
    pub cmd: Option<HistoryCmd>,
    #[command(flatten)]
    pub list: ListArgs,
}

#[derive(Args, Debug, Clone, Default)]
pub struct ListArgs {
    /// Only commands started within this time: 30m, 12h, 2d, 1w.
    #[arg(long)]
    pub since: Option<String>,
    /// Only commands whose command line or output contains this text (any case).
    #[arg(long)]
    pub grep: Option<String>,
    /// Only commands that exited with a non-zero code.
    #[arg(long)]
    pub failed: bool,
    /// Most recent commands to list.
    #[arg(long, default_value_t = DEFAULT_LIMIT)]
    pub limit: usize,
    /// Keep running and print commands as any terminal on this machine finishes them.
    #[arg(long)]
    pub tail: bool,
    /// Write the history as an HTML page and open it in the browser (live with --tail).
    #[arg(long)]
    pub html: bool,
}

#[derive(Subcommand, Debug)]
pub enum HistoryCmd {
    /// Print one command's full recorded output (by id or a unique id prefix).
    Show { id: String },
    /// Delete the whole local history.
    Clear,
}

// ------------------------------------------------------------------ recording

/// An invocation being recorded.
#[derive(Debug)]
struct Pending {
    started: Instant,
    started_at: i64,
    argv: Vec<String>,
    cwd: String,
    global: Option<Global>,
}

// One command per process: the recording starts before parsing and ends at
// any exit path (including `process::exit` in exec sessions), so it lives
// beside the output capture rather than being threaded through every command.
static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

/// Whether `FORGE_HISTORY` leaves recording on.
#[must_use]
pub fn enabled_by_env() -> bool {
    let v = std::env::var(ENV_SWITCH).unwrap_or_default().to_ascii_lowercase();

    !matches!(v.trim(), "off" | "0" | "false" | "no")
}

/// Whether this invocation is being recorded.
#[must_use]
pub fn recording() -> bool {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).is_some()
}

/// Starts recording this invocation (before the command line is parsed).
pub fn begin(argv: &[String]) {
    if !enabled_by_env() {
        return;
    }

    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let pending = Pending { started: Instant::now(), started_at: now_ms(), argv: argv.to_vec(), cwd, global: None };
    *PENDING.lock().unwrap_or_else(PoisonError::into_inner) = Some(pending);
    capture::start();
}

/// Keeps the parsed global flags, or stops recording for `--no-history`
/// and for `forge history` itself.
pub fn attach(global: &Global, is_history: bool) {
    if global.no_history || is_history {
        cancel();

        return;
    }

    if let Some(p) = PENDING.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
        p.global = Some(global.clone());
    }
}

/// Stops recording without writing anything.
pub fn cancel() {
    PENDING.lock().unwrap_or_else(PoisonError::into_inner).take();
    capture::take();
}

/// Whether a command line that failed to parse should still be recorded.
#[must_use]
pub fn wanted_unparsed(argv: &[String]) -> bool {
    let first_word = argv.iter().skip(1).find(|a| !a.starts_with('-'));

    !argv.iter().any(|a| a == "--no-history") && first_word.map(String::as_str) != Some("history")
}

/// Writes the entry for this invocation. History never fails a command: a
/// write error is reported on stderr and the command's exit code stands.
pub fn finish(exit_code: i32) {
    let Some(p) = PENDING.lock().unwrap_or_else(PoisonError::into_inner).take() else { return };
    let (raw, dropped) = capture::take().unwrap_or_default();
    let entry = build_entry(p, exit_code, &raw, dropped);
    let written = Store::open().and_then(|s| s.append(&entry, now_ms()));

    if let Err(e) = written {
        crate::errln!("forge: could not record history ({}); set {ENV_SWITCH}=off to stop recording", e.message);
    }
}

fn build_entry(p: Pending, exit_code: i32, raw: &str, dropped: u64) -> Entry {
    let mut output = redact::text(&capture::strip_ansi(raw));

    if dropped > 0 {
        output.push_str(&format!("\n[… {dropped} more bytes not recorded]\n"));
    }

    let (context, server) = p.global.as_ref().map(whereabouts).unwrap_or_default();
    let mut argv = redact::argv(&<crate::Cli as clap::CommandFactory>::command(), &p.argv);

    // `./target/debug/forge` and `C:\tools\forge.exe` both show as `forge`.
    if let Some(first) = argv.first_mut() {
        *first = program_name(first);
    }

    Entry {
        id: format!("{}-{}", p.started_at, std::process::id()),
        started_at: p.started_at,
        duration_ms: u64::try_from(p.started.elapsed().as_millis()).unwrap_or(u64::MAX),
        exit_code,
        cwd: p.cwd,
        argv,
        context,
        server,
        output,
        truncated_bytes: dropped,
        version: crate::VERSION.to_owned(),
    }
}

fn program_name(path: &str) -> String {
    let base = path.rsplit(['/', '\\']).next().unwrap_or(path);

    base.strip_suffix(".exe").unwrap_or(base).to_owned()
}

/// The context and server the command ran against, as far as flags and the
/// config say (without the checks `target()` makes, which already ran).
fn whereabouts(g: &Global) -> (Option<String>, Option<String>) {
    // A missing or unreadable config only means no context to record.
    let cfg = crate::ctx::Config::load().unwrap_or_default();
    let context = g.context.clone().or(cfg.current);
    let server =
        g.server.clone().or_else(|| context.as_ref().and_then(|c| cfg.contexts.get(c)).map(|c| c.server.clone()));

    (context, server.map(|s| without_userinfo(&s)))
}

/// Drops `user:password@` from a URL.
fn without_userinfo(s: &str) -> String {
    match url::Url::parse(s) {
        Ok(mut u) if !u.username().is_empty() || u.password().is_some() => {
            // Only fails for URLs that cannot have credentials, which these do.
            let _ = u.set_username("");
            let _ = u.set_password(None);

            u.to_string()
        }
        _ => s.to_owned(),
    }
}

fn now_ms() -> i64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();

    i64::try_from(since.as_millis()).unwrap_or(i64::MAX)
}

// ------------------------------------------------------------------ commands

/// `forge history …`
pub async fn run(g: &Global, args: HistoryArgs) -> Result<()> {
    let store = Store::open()?;

    match args.cmd {
        Some(HistoryCmd::Show { id }) => show(g, store, &id).await,
        Some(HistoryCmd::Clear) => {
            let dir = store.dir().display().to_string();
            let removed = blocking(move || store.clear()).await?;
            out::result(g.output, &json!({ "cleared_files": removed, "dir": dir }), None);

            Ok(())
        }
        None => list(g, store, args.list).await,
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> Result<T> + Send + 'static) -> Result<T> {
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| CliError::new(Exit::General, format!("history reader stopped: {e}")))?
}

fn filter_of(a: &ListArgs) -> Result<Filter> {
    let since_ms = a.since.as_deref().map(filter::parse_since).transpose()?.map(|d| now_ms() - d);

    Ok(Filter { since_ms, grep: a.grep.clone(), failed: a.failed })
}

const COLS: &[Col] = &[
    ("ID", "/id"),
    ("STARTED", "/started_at"),
    ("EXIT", "/exit_code"),
    ("DURATION", "/duration"),
    ("CONTEXT", "/context"),
    ("COMMAND", "/command"),
];

/// A list row: the entry without its output.
fn row(e: &Entry) -> Value {
    json!({
        "id": e.id,
        "started_at": e.started_at,
        "exit_code": e.exit_code,
        "duration_ms": e.duration_ms,
        "duration": duration(e.duration_ms),
        "cwd": e.cwd,
        "context": e.context,
        "server": e.server,
        "command": e.command(),
        "argv": e.argv,
        "output_bytes": e.output.len(),
    })
}

fn duration(ms: u64) -> String {
    match ms {
        0..1_000 => format!("{ms} ms"),
        1_000..60_000 => format!("{:.1} s", ms as f64 / 1000.0),
        _ => format!("{} min {} s", ms / 60_000, (ms % 60_000) / 1000),
    }
}

async fn list(g: &Global, store: Store, a: ListArgs) -> Result<()> {
    let f = filter_of(&a)?;

    let matching = {
        let store = store.clone();
        let f = f.clone();
        let limit = a.limit.max(1);
        blocking(move || store.load_matching(now_ms(), |e| f.matches(e), limit)).await?
    };

    match (a.html, a.tail) {
        (true, true) => serve_live(store, matching).await,
        (true, false) => write_page(g, &matching).await,
        (false, true) => follow(g, store, &f, &matching).await,
        (false, false) => {
            let rows: Vec<Value> = matching.iter().map(row).collect();
            out::result(g.output, &Value::Array(rows), Some(COLS));

            Ok(())
        }
    }
}

/// One line per entry for `--tail` (NDJSON in machine formats).
fn print_tail(g: &Global, e: &Entry) {
    if g.output.is_machine() {
        crate::outln!("{}", row(e));

        return;
    }

    crate::outln!(
        "{}  {:>3}  {:>9}  {}",
        out::local_datetime(e.started_at),
        e.exit_code,
        duration(e.duration_ms),
        e.command()
    );
}

async fn follow(g: &Global, store: Store, f: &Filter, recent: &[Entry]) -> Result<()> {
    for e in recent.iter().skip(recent.len().saturating_sub(10)) {
        print_tail(g, e);
    }

    let mut tail = blocking(move || Tailer::from_end(store)).await?;

    if !g.output.is_machine() {
        crate::errln!("Following new commands; Ctrl-C stops.");
    }

    loop {
        tokio::select! {
            _ = tokio::signal::ctrl_c() => return Ok(()),
            () = tokio::time::sleep(TAIL_EVERY) => {}
        }

        let (fresh, back) = blocking(move || {
            let fresh = tail.poll()?;

            Ok((fresh, tail))
        })
        .await?;
        tail = back;

        for e in fresh.iter().filter(|e| f.matches(e)) {
            print_tail(g, e);
        }
    }
}

async fn write_page(g: &Global, entries: &[Entry]) -> Result<()> {
    let page = html::render(entries, false, None);
    let path = std::env::temp_dir().join(format!("forge-history-{}.html", forge_secrets::crypto::random_token::<9>()));
    let target = path.clone();
    blocking(move || write_new_private(&target, page.as_bytes())).await?;

    let shown = path.display().to_string();

    if !crate::login::open_browser(&shown) {
        crate::errln!("Could not open a browser; open the file above.");
    }

    out::result(g.output, &json!({ "path": shown, "entries": entries.len() }), None);

    Ok(())
}

/// Creates `path` (which must not exist) readable by the owner only. The
/// temporary directory itself is shared, so its permissions are left alone.
fn write_new_private(path: &std::path::Path, data: &[u8]) -> Result<()> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut f = opts.open(path)?;
    std::io::Write::write_all(&mut f, data)?;

    Ok(())
}

async fn serve_live(store: Store, entries: Vec<Entry>) -> Result<()> {
    let server = serve::Server::bind(store, entries).await?;
    let url = server.url();
    crate::errln!("Serving live history at {url}\n(local only; Ctrl-C stops)");

    if !crate::login::open_browser(&url) {
        crate::errln!("Could not open a browser; open the URL above.");
    }

    tokio::select! {
        r = server.run() => r,
        _ = tokio::signal::ctrl_c() => Ok(()),
    }
}

async fn show(g: &Global, store: Store, id: &str) -> Result<()> {
    let wanted = id.to_owned();
    let all = blocking(move || store.load_matching(now_ms(), |e| e.id.starts_with(&wanted), usize::MAX)).await?;
    let found: Vec<&Entry> = all.iter().filter(|e| e.id == id || e.id.starts_with(id)).collect();
    let e = match found.as_slice() {
        [] => return Err(CliError::new(Exit::NotFound, format!("no history entry `{id}`")).with_code("not_found")),
        [one] => *one,
        many => match many.iter().find(|e| e.id == id) {
            Some(exact) => *exact,
            None => return Err(CliError::usage(format!("`{id}` matches {} entries; give more of the id", many.len()))),
        },
    };

    if g.output.is_machine() {
        let v = serde_json::to_value(e).map_err(|x| CliError::new(Exit::General, x.to_string()))?;
        out::result(g.output, &v, None);

        return Ok(());
    }

    crate::errln!(
        "# {}\n# exit {} · {} · {} · {}",
        e.command(),
        e.exit_code,
        duration(e.duration_ms),
        out::local_datetime(e.started_at),
        e.cwd
    );
    out::emit(&e.output);

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unparsed_lines_skip_history_and_opt_out() {
        let v = |s: &str| s.split(' ').map(str::to_owned).collect::<Vec<_>>();

        assert!(wanted_unparsed(&v("forge nodes lst")));
        assert!(!wanted_unparsed(&v("forge history --bogus")));
        assert!(!wanted_unparsed(&v("forge --no-history nodes lst")));
    }

    #[test]
    fn entry_is_redacted_before_write() {
        let p = Pending {
            started: Instant::now(),
            started_at: 1_000,
            argv: ["forge", "--token", "abc", "nodes", "list"].map(str::to_owned).to_vec(),
            cwd: "/w".into(),
            global: None,
        };
        let e = build_entry(p, 3, "\x1b[31mtoken: secret-value\x1b[0m\nok\n", 42);

        assert_eq!(e.argv, ["forge", "--token", "•••", "nodes", "list"]);
        assert!(e.output.starts_with("token: •••\nok\n"), "{}", e.output);
        assert!(e.output.contains("[… 42 more bytes not recorded]"));
        assert_eq!((e.exit_code, e.truncated_bytes), (3, 42));
    }

    #[test]
    fn program_names() {
        assert_eq!(program_name("./target/debug/forge"), "forge");
        assert_eq!(program_name("C:\\tools\\forge.exe"), "forge");
    }

    #[test]
    fn userinfo_is_dropped() {
        assert_eq!(without_userinfo("https://u:p@forge.example.com/"), "https://forge.example.com/");
        assert_eq!(without_userinfo("https://forge.example.com"), "https://forge.example.com");
    }
}
