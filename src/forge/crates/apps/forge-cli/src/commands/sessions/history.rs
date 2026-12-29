//! `forge sessions history` and `forge sessions commands`: the command log
//! (D-325).

use clap::{Args, ValueEnum};
use serde_json::Value;

use crate::api::Api;
use crate::commands::audit::{parse_since, parse_time_back};
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::lookup::{enc, node_id};
use crate::{Global, connect, target};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Kind {
    /// A shell on a node.
    Terminal,
    /// A shell in a container.
    Container,
    /// `forge nodes exec`.
    Exec,
}

/// `forge sessions history`.
#[derive(Args, Debug)]
pub struct SessionArgs {
    #[command(flatten)]
    sent: SentArgs,
    #[arg(long, value_enum)]
    kind: Option<Kind>,
    #[command(flatten)]
    of: HistoryArgs,
}

/// What the commands sent have to be.
#[derive(Args, Debug)]
pub struct SentArgs {
    /// Only sessions that sent a command with this text in it.
    #[arg(long, visible_alias = "contains")]
    search: Option<String>,
    /// Only commands sent that did not end with exit status 0, or whose
    /// result is not known.
    #[arg(long)]
    failed: bool,
    /// Only those with a recording, or kept output, that can be watched.
    #[arg(long)]
    with_recording: bool,
}

/// `forge nodes exec-history`.
#[derive(Args, Debug)]
pub struct ExecHistoryArgs {
    #[command(flatten)]
    sent: SentArgs,
    #[command(flatten)]
    of: HistoryArgs,
}

#[derive(Args, Debug)]
pub struct HistoryArgs {
    /// Only your own terminals.
    #[arg(long)]
    mine: bool,
    /// Only this person's terminals: name, email or id.
    #[arg(long)]
    user: Option<String>,
    /// Only this node: name or id.
    #[arg(long)]
    node: Option<String>,
    /// Only this environment (id).
    #[arg(long)]
    environment: Option<String>,
    /// Only one terminal session (id).
    #[arg(long)]
    session: Option<String>,
    /// Only newer entries: a duration (`30m`, `12h`, `7d`), a time such as
    /// `2026-11-20T02:00Z`, or epoch milliseconds.
    #[arg(long, visible_alias = "from")]
    since: Option<String>,
    /// Only older entries, written the same way.
    #[arg(long, visible_alias = "to")]
    until: Option<String>,
    /// Another workspace (id).
    #[arg(long)]
    workspace: Option<String>,
    #[command(flatten)]
    paging: out::Paging,
}

#[derive(Args, Debug)]
pub struct CommandArgs {
    /// Only commands with this text in them.
    #[arg(long)]
    search: Option<String>,
    /// Also commands that scripts and other commands started.
    #[arg(long)]
    started: bool,
    #[arg(long, value_enum)]
    kind: Option<Kind>,
    #[command(flatten)]
    of: HistoryArgs,
}

async fn query(api: &mut Api, a: HistoryArgs, kind: Option<Kind>) -> Result<(String, out::Page)> {
    let mut q = String::new();

    if a.mine {
        q.push_str("&mine=true");
    }

    if let Some(n) = &a.node {
        let id = node_id(api, n).await?;
        q.push_str(&format!("&server={}", enc(&id)));
    }

    let kind = kind.and_then(|k| k.to_possible_value()).map(|v| v.get_name().to_owned());

    for (k, v) in [
        ("user", a.user),
        ("environment", a.environment),
        ("session", a.session),
        ("kind", kind),
        ("workspace", a.workspace),
    ] {
        if let Some(v) = v {
            q.push_str(&format!("&{k}={}", enc(&v)));
        }
    }

    if let Some(s) = a.since {
        q.push_str(&format!("&since={}", parse_since(&s)?));
    }

    if let Some(u) = a.until {
        q.push_str(&format!("&until={}", parse_time_back("--until", &u)?));
    }

    Ok((q, a.paging.into()))
}

/// Pages of up to 500, until the page asked for is covered.
async fn fetch(api: &mut Api, path: &str, query: &str, page: &out::Page) -> Result<(Vec<Value>, out::Total)> {
    let want = page.fetch();
    let mut rows: Vec<Value> = Vec::new();
    let mut before = String::new();

    loop {
        let per = want.map_or(500, |w| w.saturating_sub(rows.len()).clamp(1, 500));
        let mut p = api.get(&format!("{path}?limit={per}{query}{before}")).await?;

        if let Value::Array(items) = p["items"].take() {
            rows.extend(items);
        }

        let Some(next) = p["next"].as_str() else { return Ok((rows, out::Total::Rows)) };

        if want.is_some_and(|w| rows.len() >= w) {
            return Ok((rows, out::Total::AtLeast));
        }

        before = format!("&before={}", enc(next));
    }
}

fn sent_query(q: &mut String, a: &SentArgs) {
    if let Some(s) = &a.search {
        q.push_str(&format!("&q={}", enc(s)));
    }

    if a.failed {
        q.push_str("&failed=true");
    }

    if a.with_recording {
        q.push_str("&recording=true");
    }
}

pub(super) async fn sessions(g: &Global, api: &mut Api, a: SessionArgs) -> Result<()> {
    let (mut q, page) = query(api, a.of, a.kind).await?;
    sent_query(&mut q, &a.sent);
    let (rows, total) = fetch(api, "/api/v1/command-log/sessions", &q, &page).await?;
    let cols: &[Col] = &[
        ("STARTED", "/started_at"),
        ("ENDED", "/ended_at"),
        ("PERSON", "/person"),
        ("KIND", "/kind"),
        ("NODE", "/node/name"),
        ("CONTAINER", "/container"),
        ("LOGIN", "/login"),
        ("SENT", "/sent/text"),
        ("EXIT", "/outcome/exit_status"),
        ("RECORDED", "/recorded"),
        ("RECORDING", "/recording/bytes"),
        ("ID", "/id"),
    ];
    out::list(g.output, rows, Some(cols), page, total);

    Ok(())
}

/// Commands sent with `forge nodes exec`, newest first.
pub async fn exec_history(g: &Global, a: ExecHistoryArgs) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let (mut q, page) = query(&mut api, a.of, Some(Kind::Exec)).await?;
    sent_query(&mut q, &a.sent);
    let (rows, total) = fetch(&mut api, "/api/v1/command-log/sessions", &q, &page).await?;
    let cols: &[Col] = &[
        ("STARTED", "/started_at"),
        ("PERSON", "/person"),
        ("FROM", "/source_ip"),
        ("NODE", "/node/name"),
        ("LOGIN", "/login"),
        ("EXIT", "/outcome/exit_status"),
        ("ENDED BY", "/outcome/reason"),
        ("COMMAND", "/sent/text"),
    ];
    out::list(g.output, rows, Some(cols), page, total);

    Ok(())
}

pub(super) async fn commands(g: &Global, api: &mut Api, a: CommandArgs) -> Result<()> {
    let (mut q, page) = query(api, a.of, a.kind).await?;

    if let Some(s) = a.search {
        q.push_str(&format!("&q={}", enc(&s)));
    }

    if a.started {
        q.push_str("&started=true");
    }

    let (rows, total) = fetch(api, "/api/v1/command-log/commands", &q, &page).await?;
    let cols: &[Col] = &[
        ("AT", "/at"),
        ("PERSON", "/session/person"),
        ("NODE", "/session/node/name"),
        ("CONTAINER", "/session/container"),
        ("ACCOUNT", "/account"),
        ("DIRECTORY", "/directory"),
        ("LEFT OUT", "/skipped"),
        ("COMMAND", "/command"),
    ];
    out::list(g.output, rows, Some(cols), page, total);

    Ok(())
}
