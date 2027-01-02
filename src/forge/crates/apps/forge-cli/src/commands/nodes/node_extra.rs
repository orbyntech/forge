//! Node extras: processes and more.

use clap::Subcommand;
use forge_api_types::process::{PriorityInput, SignalInput};
use serde_json::{Value, json};

use crate::api::Api;
use crate::error::{CliError, Exit, Result};
use crate::out::{self};
use crate::support::confirm;
use crate::{Global, connect, target};

use crate::support::lookup::*;

use super::*;

#[derive(Subcommand, Debug)]
pub enum NodeExtraCmd {
    /// Create a one-time enrollment token for a new node (printed once), or
    /// list and revoke unused ones.
    #[command(args_conflicts_with_subcommands = true, subcommand_negates_reqs = true)]
    EnrollToken {
        #[command(subcommand)]
        action: Option<super::EnrollTokenCmd>,
        /// Cluster the node joins (id or name).
        #[arg(long)]
        cluster: Option<String>,
        /// Expected host name, shown until the node enrolls.
        #[arg(long)]
        hostname: Option<String>,
        /// Validity in minutes (1-1440).
        #[arg(long, default_value_t = 60)]
        ttl_minutes: u32,
    },
    /// Live metrics of one node, or the latest of every node.
    Metrics { node: Option<String> },
    /// A node's resource history from the analytics database.
    History {
        node: String,
        /// Hours back from now (1-9600). Up to 48 hours gives minute points,
        /// more gives hourly points.
        #[arg(long, default_value_t = 24)]
        hours: u32,
    },
    /// A node report: trends, peaks and the top processes by CPU and memory.
    Report {
        node: String,
        /// Hours back from now (1-9600).
        #[arg(long, default_value_t = 168)]
        hours: u32,
    },
    /// The analytics database: engine, readiness and buffered rows.
    Analytics,
    /// Health observations of a node: current values, or one check's history.
    Health {
        node: String,
        /// Only subjects starting with this, e.g. `health.readiness`.
        #[arg(long)]
        prefix: Option<String>,
        /// Show the history of this subject instead of current values.
        #[arg(long, value_name = "SUBJECT")]
        history: Option<String>,
        /// Most rows to show (1-1000).
        #[arg(long, default_value_t = 200)]
        limit: u32,
    },
    /// Top processes on a node.
    Processes {
        node: String,
        /// cpu, mem, pid, time or name (default cpu).
        #[arg(long)]
        sort: Option<String>,
        #[arg(long, default_value_t = 25)]
        limit: u32,
        /// Only processes whose command contains this text.
        #[arg(long)]
        filter: Option<String>,
    },
    /// End a process, or with --tree the process and its descendants (MFA).
    /// Linux sends a signal; Windows ends the task (term) or the process (kill).
    Kill {
        node: String,
        /// Process id, as `forge nodes processes` shows it.
        pid: u32,
        /// Linux: term, kill, hup or int. Windows: term (End task) or kill (End process).
        #[arg(long, default_value = "term")]
        signal: String,
        /// The process's descendants too, after the process itself.
        #[arg(long)]
        tree: bool,
        /// The process's start time (seconds since the epoch). Default: read
        /// from the node's process list.
        #[arg(long)]
        start_time: Option<u64>,
        /// Do not ask for confirmation.
        #[arg(long)]
        yes: bool,
    },
    /// Change a process's priority (MFA): --nice on Linux, --class on Windows.
    Priority {
        node: String,
        /// Process id, as `forge nodes processes` shows it.
        pid: u32,
        /// Linux: nice value, -20 (highest priority) to 19.
        #[arg(long, allow_hyphen_values = true, conflicts_with = "class")]
        nice: Option<i32>,
        /// Windows: idle, below_normal, normal, above_normal or high.
        #[arg(long)]
        class: Option<String>,
        /// The process's start time (seconds since the epoch). Default: read
        /// from the node's process list.
        #[arg(long)]
        start_time: Option<u64>,
    },
    /// Reachability between this node and the others; without a node, the latest
    /// probe results of every node (or of one cluster) combined.
    Connectivity {
        /// One node (id, host name or name). Omit it for the fleet view.
        node: Option<String>,
        /// Fleet view of this cluster only (id, name or abbreviation).
        #[arg(long, conflicts_with = "node")]
        cluster: Option<String>,
        /// Probe again now instead of showing the last result (one node only).
        #[arg(long, requires = "node")]
        probe: bool,
    },
    /// Where a person may connect, and with which accounts (default: you).
    Access {
        /// Somebody else: user name, e-mail or id.
        #[arg(long)]
        user: Option<String>,
        /// Only this node (id, host name or name).
        #[arg(long)]
        node: Option<String>,
    },
    /// Accounts that can log in to a node over SSH without Forge.
    DirectLogins {
        /// Only this node (id, host name or name).
        node: Option<String>,
    },
    /// Who may use which account on which node.
    #[command(subcommand)]
    LoginGrants(super::LoginGrantsCmd),
    /// OS logins Forge may use on the node (terminal, files).
    Logins { node: String },
    /// SSH settings of the node (host key, broker access).
    Ssh { node: String },
    /// An interactive shell on the node through Forge's SSH broker (MFA).
    Terminal(crate::commands::sessions::TerminalArgs),
    /// Run one command on the node without a terminal (MFA). Arguments
    /// after `--` are passed as they are; piped stdin is forwarded.
    Exec(crate::commands::sessions::ExecArgs),
    /// Commands sent with `forge nodes exec`: who, from where, and how each
    /// ended. Your own with `--mine`; everybody's needs `remote.history`.
    ExecHistory(crate::commands::sessions::ExecHistoryArgs),
    /// Rules for commands and shells on nodes: which need a reason or an
    /// approval, and which are blocked.
    #[command(subcommand)]
    ExecRules(super::ExecRulesCmd),
    /// Commands and shells that wait for somebody's approval.
    #[command(subcommand)]
    Requests(super::RequestsCmd),
    /// Ask for more time on a node whose access window closes, or closed
    /// within the last hour.
    Extend(super::ExtendArgs),
    /// Where somebody went past an approval in an emergency.
    #[command(subcommand)]
    BreakGlass(super::BreakGlassCmd),
}

/// The process's start time (given, or from the node's list) and its name.
pub(crate) async fn process_start(api: &mut Api, id: &str, pid: u32, given: Option<u64>) -> Result<(u64, String)> {
    if let Some(t) = given {
        return Ok((t, format!("pid {pid}")));
    }

    let v = api.get(&format!("/api/v1/servers/{id}/processes?sort=pid&limit=500")).await?;

    v["processes"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|p| p["pid"].as_u64() == Some(u64::from(pid)))
        .and_then(|p| Some((p["started"].as_u64()?, p["name"].as_str().unwrap_or("?").to_owned())))
        .ok_or_else(|| {
            CliError::new(
                Exit::NotFound,
                format!("process {pid} is not in the node's list; check the PID or pass --start-time"),
            )
            .with_code("not_found")
        })
}

/// The body of `POST /api/v1/servers/{id}/processes/{pid}/signal`.
pub(super) fn signal_body(start_time: u64, signal: String, tree: bool) -> Result<Value> {
    Ok(serde_json::to_value(SignalInput { start_time, signal, tree })?)
}

/// The body of `POST /api/v1/servers/{id}/processes/{pid}/priority`.
pub(super) fn priority_body(start_time: u64, nice: Option<i32>, class: Option<String>) -> Result<Value> {
    Ok(serde_json::to_value(PriorityInput { start_time, nice, class })?)
}

/// `from=&to=` for the last `hours` hours (clamped to 1-9600).
pub(crate) fn window(hours: u32) -> String {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX));
    let from = now - i64::from(hours.clamp(1, 9600)) * 3_600_000;

    format!("from={from}&to={now}")
}

pub async fn node_extra(g: &Global, cmd: NodeExtraCmd) -> Result<()> {
    let cmd = match cmd {
        NodeExtraCmd::Metrics { node } => return metrics(g, node).await,
        NodeExtraCmd::EnrollToken { action: Some(a), .. } => return super::enroll_tokens(g, a).await,
        NodeExtraCmd::Health { node, prefix, history, limit } => return health(g, node, prefix, history, limit).await,
        NodeExtraCmd::Terminal(a) => return crate::commands::sessions::terminal(g, a).await,
        NodeExtraCmd::Exec(a) => return crate::commands::sessions::exec(g, a).await,
        NodeExtraCmd::ExecHistory(a) => return crate::commands::sessions::exec_history(g, a).await,
        NodeExtraCmd::ExecRules(cmd) => return super::exec_rules(g, cmd).await,
        NodeExtraCmd::Requests(cmd) => return super::requests(g, cmd).await,
        NodeExtraCmd::Extend(a) => return super::extend(g, a).await,
        NodeExtraCmd::BreakGlass(cmd) => return super::break_glass(g, cmd).await,
        NodeExtraCmd::Access { user, node } => return super::access(g, user, node).await,
        NodeExtraCmd::DirectLogins { node } => return super::direct_logins(g, node).await,
        NodeExtraCmd::LoginGrants(cmd) => return super::login_grants(g, cmd).await,
        other => other,
    };

    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        NodeExtraCmd::EnrollToken { action: _, cluster, hostname, ttl_minutes } => {
            let cid = match cluster {
                Some(c) => Some(cluster_id(&mut api, &c).await?),
                None => None,
            };

            let body = json!({ "cluster_id": cid, "hostname": hostname, "ttl_minutes": ttl_minutes });
            let v = api.post("/api/v1/enrollment-tokens", &body).await?;
            crate::history::capture::sensitive();

            if g.output == out::Format::Table {
                crate::errln!("This token is shown once; it enrolls one node.");
            }

            show(g, &v, None)
        }
        NodeExtraCmd::Processes { node, sort, limit, filter } => {
            let id = node_id(&mut api, &node).await?;
            let mut q = vec![format!("limit={limit}")];

            if let Some(s) = sort {
                q.push(format!("sort={}", enc(&s)));
            }

            if let Some(f) = filter {
                q.push(format!("filter={}", enc(&f)));
            }

            let v = api.get(&format!("/api/v1/servers/{id}/processes?{}", q.join("&"))).await?;
            let list = if v.is_array() { v } else { rows(&v, "/processes") };
            show(
                g,
                &list,
                Some(&[
                    ("PID", "/pid"),
                    ("USER", "/user"),
                    ("CPU", "/cpu"),
                    ("MEM%", "/mem_pct"),
                    ("COMMAND", "/name"),
                ]),
            )
        }
        NodeExtraCmd::Kill { node, pid, signal, tree, start_time, yes } => {
            let id = node_id(&mut api, &node).await?;
            let (started, name) = process_start(&mut api, &id, pid, start_time).await?;
            let what = if tree { "and its descendants " } else { "" };
            confirm(g, yes, &format!("Send `{signal}` to process {pid} ({name}) {what}on {node}?"))?;
            let body = signal_body(started, signal, tree)?;
            show(g, &api.post(&format!("/api/v1/servers/{id}/processes/{pid}/signal"), &body).await?, None)
        }
        NodeExtraCmd::Priority { node, pid, nice, class, start_time } => {
            if nice.is_none() && class.is_none() {
                return Err(CliError::usage("pass --nice (Linux) or --class (Windows)"));
            }

            let id = node_id(&mut api, &node).await?;
            let (started, _) = process_start(&mut api, &id, pid, start_time).await?;
            let body = priority_body(started, nice, class)?;
            show(g, &api.post(&format!("/api/v1/servers/{id}/processes/{pid}/priority"), &body).await?, None)
        }
        NodeExtraCmd::Connectivity { node: None, cluster, .. } => {
            super::connectivity::fleet(g, &mut api, cluster.as_deref()).await
        }
        NodeExtraCmd::Connectivity { node: Some(node), probe, .. } => {
            let id = node_id(&mut api, &node).await?;
            let path = format!("/api/v1/servers/{id}/connectivity");
            let v = if probe { api.post(&path, &json!({})).await? } else { api.get(&path).await? };
            show(g, &v, None)
        }
        NodeExtraCmd::History { node, hours } => {
            let id = node_id(&mut api, &node).await?;
            show(g, &api.get(&format!("/api/v1/servers/{id}/history?{}", window(hours))).await?, None)
        }
        NodeExtraCmd::Report { node, hours } => {
            let id = node_id(&mut api, &node).await?;
            show(g, &api.get(&format!("/api/v1/servers/{id}/report?{}", window(hours))).await?, None)
        }
        NodeExtraCmd::Analytics => show(g, &api.get("/api/v1/analytics/status").await?, None),
        NodeExtraCmd::Logins { node } => {
            let id = node_id(&mut api, &node).await?;
            show(g, &api.get(&format!("/api/v1/servers/{id}/logins")).await?, None)
        }
        NodeExtraCmd::Ssh { node } => {
            let id = node_id(&mut api, &node).await?;
            show(g, &api.get(&format!("/api/v1/servers/{id}/ssh")).await?, None)
        }
        NodeExtraCmd::Metrics { .. }
        | NodeExtraCmd::Access { .. }
        | NodeExtraCmd::DirectLogins { .. }
        | NodeExtraCmd::LoginGrants(_)
        | NodeExtraCmd::Health { .. }
        | NodeExtraCmd::Terminal { .. }
        | NodeExtraCmd::ExecHistory(_)
        | NodeExtraCmd::ExecRules(_)
        | NodeExtraCmd::Requests(_)
        | NodeExtraCmd::Extend(_)
        | NodeExtraCmd::BreakGlass(_)
        | NodeExtraCmd::Exec(_) => Ok(()),
    }
}

/// An observation value for a table: a state as is, a measurement as a
/// number with its unit (`85.3 %`), `unknown` without a value.
pub(crate) fn value_text(v: &Value) -> Value {
    if v["type"] != "measure" {
        return v["state"].clone();
    }

    let Some(milli) = v["state"]["milli"].as_i64() else { return json!("unknown") };

    #[allow(clippy::cast_precision_loss, reason = "an approximate figure for display; f64 precision is enough")]
    let n = milli as f64 / 1000.0;
    let unit = match v["state"]["unit"].as_str() {
        Some("percent") => " %",
        Some("bytes") => " B",
        Some("seconds") => " s",
        _ => "",
    };

    json!(format!("{}{unit}", (n * 10.0).round() / 10.0))
}
