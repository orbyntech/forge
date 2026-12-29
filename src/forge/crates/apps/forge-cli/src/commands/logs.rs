//! `forge logs`: search service and container logs, and follow new events.

use std::time::Duration;

use clap::{Args, Subcommand};
use forge_api_types::log::{NewLogKey, PurgeInput};
use serde_json::Value;
use serde_json::json;

use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::lookup::{enc, node_id};
use crate::support::save_export;
use crate::{Global, connect, target};

/// How often `--follow` asks for newer events.
const FOLLOW_EVERY: Duration = Duration::from_secs(2);

#[derive(Args, Debug)]
#[command(args_conflicts_with_subcommands = true)]
pub struct LogsArgs {
    #[command(subcommand)]
    cmd: Option<LogsSub>,
    /// Only these services (name or id; repeat for more).
    #[arg(long = "service", short = 's')]
    services: Vec<String>,
    /// The environment the service names are in (id or name).
    #[arg(long)]
    environment: Option<String>,
    /// Only events from these nodes (id, hostname or name; repeat for more).
    #[arg(long = "node")]
    nodes: Vec<String>,
    /// Only these levels, comma separated (`error,fatal`).
    #[arg(long = "level")]
    levels: Option<String>,
    /// Words to find, and conditions such as `Customer = 'acme' AND
    /// StatusCode >= 500`; brackets, AND, OR and NOT combine them.
    #[arg(long = "query", short = 'q')]
    query: Option<String>,
    /// Container name, or a prefix of its id.
    #[arg(long)]
    container: Option<String>,
    /// Stack name (`<environment>/<stack>`, or a compose project).
    #[arg(long)]
    stack: Option<String>,
    /// `ingest` (sent by services), `container` (Docker output), `journal`
    /// (native services), `file` (listed log files), `syslog` or `gelf`
    /// (the node's receivers).
    #[arg(long)]
    source: Option<String>,
    /// Window start: epoch ms, or back from now (`15m`, `2h`, `7d`).
    #[arg(long)]
    from: Option<String>,
    /// Window end: epoch ms, or back from now.
    #[arg(long)]
    to: Option<String>,
    /// Events per page, 1 to 500 (default 100); with `--top` values, 1 to
    /// 100 (default 10); with `--export` events, up to 100000 (the default).
    #[arg(long)]
    limit: Option<u32>,
    /// Keep printing new events until interrupted.
    #[arg(long, short = 'f')]
    follow: bool,
    /// Instead of events, print the most frequent values of this property or
    /// built-in name (`Customer`, `@Service`, `@MessageTemplate`).
    #[arg(long, value_name = "NAME", conflicts_with_all = ["follow", "export"])]
    top: Option<String>,
    /// Save every matching event, newest first, to this file: `.csv` or
    /// `.ndjson` (one JSON event per line). `-` writes JSON lines to stdout.
    #[arg(long, value_name = "FILE", conflicts_with = "follow")]
    export: Option<std::path::PathBuf>,
}

/// What `forge logs` does besides searching.
#[derive(Subcommand, Debug)]
pub enum LogsSub {
    /// Delete stored log events, for one service (`--service`) or the whole
    /// store (`--all`), all of them or those before a time. Cannot be undone;
    /// the audit log is never touched. One service needs `log.manage` on it,
    /// the whole store `analytics.configure`; both an MFA-verified session.
    /// Audited.
    Purge(PurgeArgs),
}

/// `forge logs purge`.
#[derive(Args, Debug)]
#[command(group(clap::ArgGroup::new("scope").required(true).args(["service", "all"])))]
pub struct PurgeArgs {
    /// Only this service's events (name or id).
    #[arg(long)]
    service: Option<String>,
    /// Every stored event, of all services and nodes.
    #[arg(long)]
    all: bool,
    /// The environment the service name is in (id or name).
    #[arg(long)]
    environment: Option<String>,
    /// Only events before this time: RFC 3339, epoch ms, or back from now
    /// (`7d`, `12h`).
    #[arg(long)]
    before: Option<String>,
    /// Delete without asking.
    #[arg(long)]
    yes: bool,
}

/// `--before`: back from now (`7d`), epoch ms or RFC 3339.
fn before_ms(s: &str) -> Result<i64> {
    crate::commands::audit::parse_time_back("--before", s)
        .or_else(|_| crate::commands::alerts::silences::parse_time("before", s))
}

/// The body of `POST /api/v1/logs/purge`.
fn purge_body(service_id: Option<String>, before: Option<i64>, all: bool) -> Result<Value> {
    let service_id = service_id.as_deref().map(crate::support::resolve::response_id).transpose()?;

    Ok(serde_json::to_value(PurgeInput { service_id, before, all })?)
}

/// The body of `POST /api/v1/services/{id}/log-keys`.
fn log_key_body(name: String) -> Result<Value> {
    Ok(serde_json::to_value(NewLogKey { name })?)
}

async fn purge(g: &Global, a: PurgeArgs) -> Result<()> {
    let PurgeArgs { service, all, environment, before, yes } = a;
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let before = before.as_deref().map(before_ms).transpose()?;

    let id = match &service {
        Some(s) => Some(
            crate::support::resolve::resolve_app(&mut api, s, environment.as_deref()).await?["id"]
                .as_str()
                .unwrap_or_default()
                .to_owned(),
        ),
        None => None,
    };

    let scope =
        service.as_deref().map_or_else(|| "every stored log event".to_owned(), |s| format!("the log events of {s}"));
    let when = before.map_or_else(String::new, |b| format!(" before {}", out::local_datetime(b)));
    crate::support::confirm_delete(
        g,
        &crate::support::DeletePrompt {
            what: &format!("Delete {scope}{when} ({})? This cannot be undone.", t.server),
            expected: service.as_deref().unwrap_or("purge"),
            yes,
        },
    )?;

    let v = api.post("/api/v1/logs/purge", &purge_body(id, before, all)?).await?;

    if !g.output.is_machine() {
        crate::errln!("Deleted {} log events.", v["deleted"]);
        return Ok(());
    }

    out::result(g.output, &v, None);

    Ok(())
}

const COLS: &[Col] =
    &[("TIME", "/ts"), ("LEVEL", "/level"), ("SERVICE", "/service"), ("NODE", "/node"), ("MESSAGE", "/message")];

pub async fn run(g: &Global, a: LogsArgs) -> Result<()> {
    if let Some(LogsSub::Purge(p)) = a.cmd {
        return purge(g, p).await;
    }

    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let mut params: Vec<(&str, String)> = Vec::new();

    // Names become ids, as the API takes ids only.
    let mut services = Vec::new();

    for s in &a.services {
        let v = crate::support::resolve::resolve_app(&mut api, s, a.environment.as_deref()).await?;
        services.push(v["id"].as_str().unwrap_or_default().to_owned());
    }

    let mut nodes = Vec::new();

    for n in &a.nodes {
        nodes.push(node_id(&mut api, n).await?);
    }

    let from = a.from.as_deref().map(|s| crate::commands::audit::parse_time_back("--from", s)).transpose()?;
    let to = a.to.as_deref().map(|s| crate::commands::audit::parse_time_back("--to", s)).transpose()?;

    for (k, v) in [
        ("services", (!services.is_empty()).then(|| services.join(","))),
        ("node", (!nodes.is_empty()).then(|| nodes.join(","))),
        ("levels", a.levels.clone()),
        ("q", a.query.clone()),
        // Dates in the search are read as this machine's local time.
        ("utc_offset", a.query.as_ref().map(|_| out::local_offset_minutes().to_string())),
        ("container", a.container.clone()),
        ("stack", a.stack.clone()),
        ("source", a.source.clone()),
        ("from", from.map(|m| m.to_string())),
        ("to", to.map(|m| m.to_string())),
    ] {
        if let Some(v) = v {
            params.push((k, v));
        }
    }

    let query = |more: &[(&str, String)]| -> String {
        params.iter().chain(more).map(|(k, v)| format!("{k}={}", enc(v))).collect::<Vec<_>>().join("&")
    };

    if let Some(name) = a.top {
        return top(g, &mut api, &query(&[("name", name), ("limit", a.limit.unwrap_or(10).to_string())])).await;
    }

    if let Some(file) = a.export {
        let format = export_format(&file)?;
        let mut more = vec![("format", format.to_owned())];
        more.extend(a.limit.map(|n| ("limit", n.to_string())));

        return save_export(g, &mut api, &format!("/api/v1/logs/export?{}", query(&more)), format, &file).await;
    }

    let base = query(&[("limit", a.limit.unwrap_or(100).clamp(1, 500).to_string())]);
    let page = api.get(&format!("/api/v1/logs?{base}")).await?;

    // The API answers newest first; people read oldest first.
    let mut events: Vec<Value> = page["events"].as_array().cloned().unwrap_or_default();
    events.reverse();
    out::result(g.output, &Value::Array(for_people(g, events)), Some(COLS));

    if !a.follow {
        return Ok(());
    }

    let mut newest = page["newest"].as_str().map(str::to_owned);

    loop {
        tokio::time::sleep(FOLLOW_EVERY).await;

        let after = newest.as_deref().map(|c| format!("&after={}", enc(c))).unwrap_or_default();
        let page = api.get(&format!("/api/v1/logs?{base}{after}")).await?;
        let mut events: Vec<Value> = page["events"].as_array().cloned().unwrap_or_default();

        if events.is_empty() {
            continue;
        }

        events.reverse();
        newest = page["newest"].as_str().map(str::to_owned).or(newest);

        // Machine formats get each page; people get one line per event,
        // without repeating the table header.
        if g.output.is_machine() {
            out::result(g.output, &Value::Array(events), Some(COLS));
            continue;
        }

        let text: String = for_people(g, events).iter().map(line).collect();
        out::emit(&text);
    }
}

/// `--top`: the values of one name, most frequent first.
async fn top(g: &Global, api: &mut crate::api::Api, query: &str) -> Result<()> {
    let v = api.get(&format!("/api/v1/logs/values?{query}")).await?;

    if g.output.is_machine() {
        out::result(g.output, &v, None);
        return Ok(());
    }

    out::result(g.output, &v["values"], Some(&[("COUNT", "/count"), ("VALUE", "/value")]));
    crate::errln!("{} different values in {} events; {} events have none.", v["distinct"], v["events"], v["missing"]);

    Ok(())
}

/// The format of `--export`, from the file's extension.
fn export_format(file: &std::path::Path) -> Result<&'static str> {
    let extension = file.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase);

    match extension.as_deref() {
        Some("csv") => Ok("csv"),
        Some("ndjson" | "jsonl" | "json") => Ok("ndjson"),
        _ if file.as_os_str() == "-" => Ok("ndjson"),
        _ => Err(CliError::new(Exit::Usage, "name the export file .csv or .ndjson")),
    }
}

/// People see the level as the application calls it (`Audit`); machine
/// formats keep both `level` and `level_name`.
fn for_people(g: &Global, mut events: Vec<Value>) -> Vec<Value> {
    if !g.output.is_machine() {
        for e in &mut events {
            if e["level_name"].is_string() {
                e["level"] = e["level_name"].take();
            }
        }
    }

    events
}

/// One event as a line: time, level, `service @ node`, message.
fn line(e: &Value) -> String {
    let ts = e["ts"].as_i64().map(out::local_datetime).unwrap_or_default();
    let level = e["level"].as_str().unwrap_or_default();
    let service = e["service"].as_str().or(e["container_name"].as_str()).unwrap_or("-");
    let node = e["node"].as_str().map(|n| format!(" @ {n}")).unwrap_or_default();

    format!("{ts}  {level:<11} {service}{node}  {}\n", e["message"].as_str().unwrap_or_default())
}

#[derive(Subcommand, Debug)]
pub enum LogKeysCmd {
    /// A service's ingest keys (never their tokens).
    List {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Make a key; its token is printed once (`forge services log-keys
    /// reveal` shows it again to admins).
    Create {
        #[arg(id = "service", value_name = "SERVICE")]
        app: String,
        /// A label to tell keys apart.
        #[arg(long)]
        name: String,
        #[arg(long)]
        environment: Option<String>,
    },
    /// Revoke a key: apps using it can no longer send logs.
    Revoke {
        /// The key's id.
        key: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Print a key's token. Needs `secret.read` (platform or workspace
    /// admin) and a fresh MFA; refused with an API key. Audited.
    Reveal {
        /// The key's id.
        key: String,
    },
}

const KEY_COLS: &[Col] = &[
    ("ID", "/id"),
    ("NAME", "/name"),
    ("PREFIX", "/prefix"),
    ("CREATED", "/created_at"),
    ("LAST USED", "/last_used_at"),
];

pub async fn log_keys(g: &Global, cmd: LogKeysCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        LogKeysCmd::List { app, environment } => {
            let id = service_id(&mut api, &app, environment.as_deref()).await?;
            let v = api.get(&format!("/api/v1/services/{}/log-keys", enc(&id))).await?;
            out::result(g.output, &v, Some(KEY_COLS));
        }
        LogKeysCmd::Create { app, name, environment } => {
            let id = service_id(&mut api, &app, environment.as_deref()).await?;
            let v = api.post(&format!("/api/v1/services/{}/log-keys", enc(&id)), &log_key_body(name)?).await?;
            token_out(g, &v, "/token");
        }
        LogKeysCmd::Revoke { key, yes } => {
            crate::support::confirm_delete(
                g,
                &crate::support::DeletePrompt { what: &format!("revoke log ingest key {key}"), expected: &key, yes },
            )?;
            api.call(reqwest::Method::DELETE, &format!("/api/v1/log-keys/{}", enc(&key)), None).await?;
        }
        LogKeysCmd::Reveal { key } => {
            let v = api.post(&format!("/api/v1/log-keys/{}/reveal", enc(&key)), &json!({})).await?;
            token_out(g, &v, "/token");
        }
    }

    Ok(())
}

async fn service_id(api: &mut crate::api::Api, app: &str, environment: Option<&str>) -> Result<String> {
    let v = crate::support::resolve::resolve_app(api, app, environment).await?;

    Ok(v["id"].as_str().unwrap_or_default().to_owned())
}

/// People get the bare token, for pipes; machine formats the whole answer.
fn token_out(g: &Global, v: &Value, pointer: &str) {
    crate::history::capture::sensitive();

    match v.pointer(pointer).and_then(Value::as_str) {
        Some(token) if !g.output.is_machine() => out::emit(&format!("{token}\n")),
        _ => out::result(g.output, v, None),
    }
}

#[cfg(test)]
mod tests;
