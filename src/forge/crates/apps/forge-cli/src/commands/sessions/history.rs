//! `forge sessions history` and `forge sessions commands`: the command log
//! (D-325).

use clap::{Args, ValueEnum};
use serde_json::Value;

use crate::Global;
use crate::api::Api;
use crate::commands::audit::{parse_since, parse_time_back};
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::lookup::{enc, node_id};

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Kind {
    /// A shell on a node.
    Terminal,
    /// A shell in a container.
    Container,
    /// `forge nodes exec`.
    Exec,
}

#[derive(Args, Debug)]
pub struct HistoryArgs {
    /// Only your own terminals.
    #[arg(long)]
    mine: bool,
    /// Only this person's terminals (user id).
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
    #[arg(long, value_enum)]
    kind: Option<Kind>,
    /// Only newer entries: a duration (`30m`, `12h`, `7d`) or epoch milliseconds.
    #[arg(long)]
    since: Option<String>,
    /// Only older entries, written the same way.
    #[arg(long)]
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
    #[command(flatten)]
    of: HistoryArgs,
}

async fn query(api: &mut Api, a: HistoryArgs) -> Result<(String, out::Page)> {
    let mut q = String::new();

    if a.mine {
        q.push_str("&mine=true");
    }

    if let Some(n) = &a.node {
        let id = node_id(api, n).await?;
        q.push_str(&format!("&server={}", enc(&id)));
    }

    let kind = a.kind.and_then(|k| k.to_possible_value()).map(|v| v.get_name().to_owned());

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

pub(super) async fn sessions(g: &Global, api: &mut Api, a: HistoryArgs) -> Result<()> {
    let (q, page) = query(api, a).await?;
    let (rows, total) = fetch(api, "/api/v1/command-log/sessions", &q, &page).await?;
    let cols: &[Col] = &[
        ("STARTED", "/started_at"),
        ("ENDED", "/ended_at"),
        ("PERSON", "/person"),
        ("KIND", "/kind"),
        ("NODE", "/node/name"),
        ("CONTAINER", "/container"),
        ("LOGIN", "/login"),
        ("RECORDED", "/recorded"),
        ("ID", "/id"),
    ];
    out::list(g.output, rows, Some(cols), page, total);

    Ok(())
}

pub(super) async fn commands(g: &Global, api: &mut Api, a: CommandArgs) -> Result<()> {
    let (mut q, page) = query(api, a.of).await?;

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
