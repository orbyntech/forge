//! `forge nodes requests`, `extend` and `break-glass`: what other people
//! decide about commands and shells on nodes (D-336).

use clap::{Args, Subcommand};
use forge_api_types::remote_rules::{BreakGlass, Decide, Extend, Request, Review};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::api::Api;
use crate::error::Result;
use crate::out::{self, Col};
use crate::support::confirm;
use crate::support::lookup::{enc, node_id};
use crate::{Global, connect, target};

const REQUESTS: &str = "/api/v1/remote-access/requests";
const BREAK_GLASS: &str = "/api/v1/remote-access/break-glass";

const REQUEST_COLS: &[Col] = &[
    ("ID", "/id"),
    ("STATUS", "/status"),
    ("FROM", "/from"),
    ("NODE", "/node"),
    ("ACCOUNT", "/account"),
    ("WHAT", "/what"),
    ("REASON", "/reason"),
    ("UNTIL", "/until"),
];

const BREAK_GLASS_COLS: &[Col] = &[
    ("SESSION", "/session"),
    ("WHEN", "/when"),
    ("FROM", "/from"),
    ("NODE", "/node"),
    ("ACCOUNT", "/account"),
    ("WHAT", "/what"),
    ("REASON", "/reason"),
    ("REVIEWED BY", "/reviewed_by"),
];

/// How much of a command a table shows.
const SHOWN: usize = 60;

/// A request or a use of break-glass, as a table shows it.
#[derive(Debug, Default, Serialize)]
struct Row {
    id: String,
    session: String,
    status: String,
    from: String,
    node: String,
    account: String,
    what: String,
    reason: String,
    until: String,
    when: String,
    reviewed_by: String,
}

#[derive(Subcommand, Debug)]
pub enum RequestsCmd {
    /// Your own requests, and those you can decide.
    List {
        /// Only this status: pending, approved, used, denied, cancelled, expired.
        #[arg(long)]
        status: Option<String>,
        /// Only your own.
        #[arg(long)]
        mine: bool,
        /// How many, the newest first (1 to 200, default 50).
        #[arg(long)]
        limit: Option<u32>,
    },
    /// One request with everything an approver should read.
    Show { id: String },
    /// Approve somebody else's request (MFA). Not with an API key.
    Approve {
        id: String,
        /// One line for the requester.
        #[arg(long)]
        note: Option<String>,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Refuse a request (MFA). Not with an API key.
    Deny {
        id: String,
        /// One line for the requester.
        #[arg(long)]
        note: Option<String>,
    },
    /// Take your own request back.
    Cancel { id: String },
}

#[derive(Args, Debug)]
pub struct ExtendArgs {
    /// The node.
    node: String,
    /// How many minutes more, counted from the approval (1 to 240).
    #[arg(long)]
    minutes: u32,
    /// Why you need them.
    #[arg(long)]
    reason: String,
}

#[derive(Subcommand, Debug)]
pub enum BreakGlassCmd {
    /// List them, the newest first.
    List {
        /// Only what nobody reviewed yet.
        #[arg(long)]
        open: bool,
        /// How many (1 to 200, default 50).
        #[arg(long)]
        limit: Option<u32>,
    },
    /// Note that you looked at what somebody else did (MFA).
    Review {
        /// The session, as the list shows it.
        session: String,
        /// What you found, in one line.
        #[arg(long)]
        note: String,
    },
}

fn what(kind: &str, command: Option<&str>, minutes: Option<u32>) -> String {
    let time = minutes.map_or_else(String::new, |m| format!(" for {m} minutes"));

    match (command, kind) {
        (Some(c), _) if c.chars().count() > SHOWN => format!("{}…", c.chars().take(SHOWN).collect::<String>()),
        (Some(c), _) => c.to_owned(),
        (None, "extension") => format!("more time{time}"),
        (None, _) => format!("terminal{time}"),
    }
}

impl From<&Request> for Row {
    fn from(r: &Request) -> Self {
        Self {
            id: r.id.clone(),
            status: r.status.clone(),
            from: r.requester.name.clone(),
            node: r.node.as_ref().map_or_else(String::new, |n| n.name.clone()),
            account: r.account.clone(),
            what: what(&r.kind, r.command.as_deref(), r.minutes),
            reason: r.reason.as_deref().unwrap_or("").to_owned(),
            until: if r.settled_at.is_none() || r.status == "approved" {
                out::local_datetime(r.expires_at)
            } else {
                String::new()
            },
            ..Self::default()
        }
    }
}

impl From<&BreakGlass> for Row {
    fn from(b: &BreakGlass) -> Self {
        Self {
            session: b.session.clone(),
            when: out::local_datetime(b.at),
            from: b.user.name.clone(),
            node: b.node.name.clone(),
            account: b.account.clone(),
            what: what(&b.kind, b.command.as_deref(), None),
            reason: b.reason.clone(),
            reviewed_by: b.reviewed_by.as_ref().map_or_else(|| "nobody yet".to_owned(), |r| r.name.clone()),
            ..Self::default()
        }
    }
}

fn line(name: &str, value: &str) {
    if !value.is_empty() {
        crate::outln!("{name:<13}{value}");
    }
}

/// Everything about one request, one line each.
fn show_request(g: &Global, v: &Value) -> Result<()> {
    if g.output.is_machine() {
        out::result(g.output, v, None);

        return Ok(());
    }

    let r = Request::deserialize(v)?;
    let row = Row::from(&r);
    let environments: Vec<&str> = r.environments.iter().map(|e| e.name.as_str()).collect();
    line("Request", &r.id);
    line("Status", &r.status);
    line("From", &row.from);
    line("Node", &row.node);
    line("Environment", &format!("{}{}", environments.join(", "), if r.protected { " (protected)" } else { "" }));
    line("Account", &r.account);
    line("Container", r.container.as_deref().unwrap_or(""));
    line("What", r.command.as_deref().unwrap_or(&row.what));

    if r.unusual_characters {
        crate::outln!("             WARNING: it holds hidden characters, or letters that look like others");
    }

    line("SHA-256", r.command_sha256.as_deref().unwrap_or(""));

    if let Some(hash) = &r.stdin_sha256 {
        line("Input", &format!("{} bytes, SHA-256 {hash}", r.stdin_bytes));
    }

    if r.tty {
        line("Terminal", "yes: what is typed later is not part of this");
    }

    line("Reason", &row.reason);

    for n in &r.needs {
        let from = n.group.as_ref().map_or_else(String::new, |g| format!(" from {}", g.name));
        line("Needs", &format!("{} approval(s){from}: {}", n.approvers, n.rule));
    }

    for d in &r.decisions {
        let did = if d.approve { "approved" } else { "denied" };
        let note = d.note.as_ref().map_or_else(String::new, |n| format!(": {n}"));
        line("Decision", &format!("{} {did} at {}{note}", d.by.name, out::local_datetime(d.at)));
    }

    line("Until", &row.until);
    line("Session", r.session.as_deref().unwrap_or(""));

    if r.status == "pending" {
        line("Yours", r.not_yours.as_deref().unwrap_or("you can decide this"));
    }

    Ok(())
}

async fn one(api: &mut Api, id: &str) -> Result<Value> {
    api.get(&format!("{REQUESTS}/{}", enc(id))).await
}

async fn decide(api: &mut Api, id: &str, how: &str, note: Option<String>) -> Result<Value> {
    api.post(&format!("{REQUESTS}/{}/{how}", enc(id)), &serde_json::to_value(Decide { note })?).await
}

pub async fn requests(g: &Global, cmd: RequestsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        RequestsCmd::List { status, mine, limit } => {
            let mut q = vec![format!("mine={mine}")];
            q.extend(status.map(|s| format!("status={}", enc(&s))));
            q.extend(limit.map(|l| format!("limit={l}")));
            let v = api.get(&format!("{REQUESTS}?{}", q.join("&"))).await?;

            if g.output.is_machine() {
                out::result(g.output, &v, None);

                return Ok(());
            }

            let rows: Vec<Row> = Vec::<Request>::deserialize(&v)?.iter().map(Row::from).collect();
            out::result(g.output, &serde_json::to_value(rows)?, Some(REQUEST_COLS));

            Ok(())
        }
        RequestsCmd::Show { id } => show_request(g, &one(&mut api, &id).await?),
        RequestsCmd::Approve { id, note, yes } => {
            if !yes {
                // On standard output only the result: a person reads this.
                let r = one(&mut api, &id).await?;
                show_request(g, &r)?;
            }

            confirm(g, yes, "Approve this?")?;
            show_request(g, &decide(&mut api, &id, "approve", note).await?)
        }
        RequestsCmd::Deny { id, note } => show_request(g, &decide(&mut api, &id, "deny", note).await?),
        RequestsCmd::Cancel { id } => {
            show_request(g, &api.post(&format!("{REQUESTS}/{}/cancel", enc(&id)), &Value::Null).await?)
        }
    }
}

/// `forge nodes extend`: more time after an access window.
pub async fn extend(g: &Global, a: ExtendArgs) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;
    let body = Extend { server_id: node_id(&mut api, &a.node).await?, minutes: a.minutes, reason: a.reason };
    let v = api.post("/api/v1/remote-access/extensions", &serde_json::to_value(body)?).await?;

    show_request(g, &v)
}

pub async fn break_glass(g: &Global, cmd: BreakGlassCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    let (v, entries) = match cmd {
        BreakGlassCmd::List { open, limit } => {
            let limit = limit.map_or_else(String::new, |l| format!("&limit={l}"));
            let v = api.get(&format!("{BREAK_GLASS}?open={open}{limit}")).await?;
            let entries = Vec::<BreakGlass>::deserialize(&v)?;

            (v, entries)
        }
        BreakGlassCmd::Review { session, note } => {
            let body = serde_json::to_value(Review { note })?;
            let v = api.post(&format!("{BREAK_GLASS}/{}/review", enc(&session)), &body).await?;
            let entry = BreakGlass::deserialize(&v)?;

            (v, vec![entry])
        }
    };

    if g.output.is_machine() {
        out::result(g.output, &v, None);
    } else {
        let rows: Vec<Row> = entries.iter().map(Row::from).collect();
        out::result(g.output, &serde_json::to_value(rows)?, Some(BREAK_GLASS_COLS));
    }

    Ok(())
}
