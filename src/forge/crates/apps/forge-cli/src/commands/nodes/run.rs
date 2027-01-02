//! `forge nodes`: list, inspect and manage nodes.

use std::time::Duration;

use clap::Subcommand;
use forge_api_types::name::DnsNameRequest;
use forge_api_types::node::{AcceptHostnameRequest, RenameRequest, RevokeRequest};
use forge_api_types::tag::SetTags;
use serde_json::{Value, json};

use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::{Global, connect, target};

use crate::support::*;

/// `4 vCPU · 7.8 GiB RAM · 64 GiB disk` from a telemetry sample.
pub(crate) fn specs(m: &Value) -> String {
    let gib = |b: Option<u64>| b.map(|b| format!("{:.1} GiB", b as f64 / (1u64 << 30) as f64));
    let parts: Vec<String> = [
        m["cpus"].as_u64().filter(|c| *c > 0).map(|c| format!("{c} vCPU")),
        gib(m["mem_total_bytes"].as_u64().or(m["mem_total"].as_u64()).filter(|b| *b > 0)).map(|x| format!("{x} RAM")),
        gib(m["disk_total_bytes"].as_u64().or(m["disk_total"].as_u64()).filter(|b| *b > 0))
            .map(|x| format!("{x} disk")),
    ]
    .into_iter()
    .flatten()
    .collect();

    if parts.is_empty() { "-".into() } else { parts.join(" · ") }
}

pub(crate) const NODE_COLS: &[Col] = &[
    ("ID", "/id"),
    ("HOSTNAME", "/hostname"),
    ("NAME", "/display_name"),
    ("STATUS", "/status"),
    ("OS", "/os_label"),
    ("SPECS", "/specs"),
    ("AGENT", "/agent_version"),
    ("CLUSTER", "/cluster"),
];

#[derive(Subcommand, Debug)]
pub enum NodesCmd {
    /// List nodes you can see.
    List {
        /// Only nodes in this cluster (id, name or abbreviation).
        #[arg(long)]
        cluster: Option<String>,
        /// Only nodes in this workspace (id).
        #[arg(long)]
        workspace: Option<String>,
        #[command(flatten)]
        paging: out::Paging,
    },
    /// Show one node (id, hostname or display name).
    #[command(alias = "show")]
    Get { node: String },
    /// A node's tags: list them, or change them with --set, --add or --remove.
    Tags {
        node: String,
        /// Replace all tags (comma-separated; empty clears them).
        #[arg(long, value_delimiter = ',', conflicts_with_all = ["add", "remove"])]
        set: Option<Vec<String>>,
        /// Add tags (comma-separated).
        #[arg(long, value_delimiter = ',')]
        add: Vec<String>,
        /// Remove tags (comma-separated).
        #[arg(long, value_delimiter = ',')]
        remove: Vec<String>,
    },
    /// Send a read-only command (ping | collect_facts | service_status) and
    /// print its result.
    Command {
        node: String,
        kind: String,
        /// Service name (service_status).
        #[arg(long)]
        name: Option<String>,
        /// Print the queued job and return at once (follow it with
        /// `forge jobs watch <id>`).
        #[arg(long)]
        no_wait: bool,
        /// How long to wait for the result (exit 8 when it is not there yet;
        /// the job keeps running).
        #[arg(long, default_value_t = 25)]
        timeout_secs: u64,
    },
    /// Rename a node in the console (display name).
    Rename { node: String, name: String },
    /// Use the hostname a node reports after its machine was renamed. The
    /// display name and the DNS label stay.
    AcceptHostname {
        node: String,
        /// Skip the confirmation prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Set a node's DNS label (`web-1` → `web-1.local`); an empty label
    /// goes back to the one derived from its name. Every node's hosts file
    /// follows.
    DnsName { node: String, label: String },
    /// Drain a node: placement skips it and Forge moves its movable services
    /// to other nodes; services with local data stay and raise an alert.
    Drain {
        node: String,
        /// Skip the confirmation prompt.
        #[arg(long)]
        yes: bool,
    },
    /// Undrain a node: it takes new placements again.
    Undrain { node: String },
    /// Browse and manage files on a node (File Explorer).
    #[command(subcommand)]
    Files(crate::commands::nodes::files::FilesCmd),
    /// Revoke a node's agent certificate (it can no longer connect).
    Revoke {
        node: String,
        /// One-time code from your authenticator app. Asked for on a
        /// terminal when the server requires MFA and you have enrolled.
        #[arg(long)]
        code: Option<String>,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    /// Remove a node for good: revokes its certificate and deletes the node
    /// with its services, stack parts, settings and history. The machine can
    /// enroll again under the same name as a fresh node.
    Remove {
        node: String,
        /// One-time code from your authenticator app. Asked for on a
        /// terminal when the server requires MFA and you have enrolled.
        #[arg(long)]
        code: Option<String>,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
    #[command(flatten)]
    Extra(crate::commands::nodes::NodeExtraCmd),
}

pub async fn nodes(g: &Global, cmd: NodesCmd) -> Result<()> {
    let cmd = match cmd {
        NodesCmd::Files(f) => return crate::commands::nodes::files::run(g, f).await,
        NodesCmd::Extra(x) => return crate::commands::nodes::node_extra(g, x).await,
        other => other,
    };

    let remove = matches!(cmd, NodesCmd::Remove { .. });
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        NodesCmd::List { cluster, workspace, paging } => {
            let path = match &workspace {
                Some(w) => format!("/api/v1/servers?workspace={}", enc(w)),
                None => "/api/v1/servers".to_owned(),
            };

            let mut v = api.get(&path).await?;

            // The API has no cluster filter: resolve the name to an id here
            // (the context's default cluster may be a name too).
            if let Some(c) = cluster.or(t.default_cluster.clone()) {
                let id = crate::support::lookup::cluster_id(&mut api, &c).await?;

                if let Value::Array(rows) = &mut v {
                    filter_cluster(rows, &id);
                }
            }

            // Hardware from live telemetry (best effort: offline nodes show "-").
            let latest = api.get("/api/v1/metrics/latest").await.unwrap_or(Value::Null);

            for s in v.as_array_mut().into_iter().flatten() {
                let id = s["id"].as_str().unwrap_or_default().to_owned();

                // Saved facts (server ≥ issue #8 tags/facts) first, live telemetry otherwise.
                let m = if s["facts"].is_object() { s["facts"].clone() } else { latest[id.as_str()].clone() };
                s["specs"] = json!(specs(&m));
                let os = s["facts"]["os_version"].as_str().or(s["os"].as_str()).unwrap_or("-").to_owned();
                s["os_label"] = json!(format!("{os} {}", s["arch"].as_str().unwrap_or_default()).trim().to_owned());
            }

            let mut rows = rows_of(v);
            crate::support::lookup::add_cluster_names(&mut api, &mut rows).await;
            let renamed: Vec<String> = rows.iter().filter_map(renamed_note).collect();
            out::list(g.output, rows, Some(NODE_COLS), paging.into(), out::Total::Rows);

            if !g.output.is_machine() {
                for note in renamed {
                    crate::errln!("{note}");
                }
            }

            Ok(())
        }
        NodesCmd::Get { node } => {
            let v = resolve_node(&mut api, &node).await?;
            show(g, &v, None)
        }
        NodesCmd::Tags { node, set, add, remove } => {
            let id = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let path = format!("/api/v1/tags/server/{id}");
            let current: Vec<String> =
                serde_json::from_value(api.get(&path).await?["tags"].clone()).unwrap_or_default();
            let clean = |v: Vec<String>| -> Vec<String> {
                v.into_iter().map(|t| t.trim().to_owned()).filter(|t| !t.is_empty()).collect()
            };

            let wanted = match set {
                Some(s) => Some(clean(s)),
                None if add.is_empty() && remove.is_empty() => None,
                None => {
                    let (add, remove) = (clean(add), clean(remove));
                    let mut t: Vec<String> = current.iter().filter(|t| !remove.contains(t)).cloned().collect();

                    for a in add {
                        if !t.contains(&a) {
                            t.push(a);
                        }
                    }

                    Some(t)
                }
            };

            let v = match wanted {
                Some(tags) => api.call(reqwest::Method::PUT, &path, Some(&tags_body(tags)?)).await?,
                None => json!({ "tags": current }),
            };

            show(g, &v, None)
        }
        NodesCmd::Command { node, kind, name, no_wait, timeout_secs } => {
            let id = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let mut command = json!({ "type": kind });

            if let Some(n) = name {
                command["name"] = json!(n);
            }

            let job = api.post(&format!("/api/v1/servers/{id}/commands"), &json!({ "command": command })).await?;
            let job_id = job["id"].as_str().unwrap_or_default().to_owned();
            if no_wait || job_id.is_empty() {
                if g.output.is_machine() {
                    return show(g, &job, None);
                }

                crate::outln!("{job_id}");
                crate::errln!("queued; follow it with `forge jobs watch {job_id}`");

                return Ok(());
            }

            let done = wait_jobs(&mut api, std::slice::from_ref(&job_id), Duration::from_secs(timeout_secs)).await;
            match done {
                Ok(jobs) => {
                    let j = jobs.into_iter().next().unwrap_or(Value::Null);
                    let output = j["state"]["output"].clone();
                    if g.output.is_machine() {
                        return show(g, &json!({ "job_id": job_id, "status": j["status"], "result": output }), None);
                    }

                    show(g, &command_result(&kind, &output), None)
                }
                Err(e) if e.exit == Exit::Timeout => Err(CliError::new(
                    Exit::Timeout,
                    format!(
                        "{kind} on {node} has no result after {timeout_secs}s; it keeps running: `forge jobs watch {job_id}`"
                    ),
                )),
                Err(e) => Err(e),
            }
        }
        NodesCmd::Rename { node, name } => {
            let id = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let v = api
                .call(reqwest::Method::PUT, &format!("/api/v1/servers/{id}/name"), Some(&rename_body(name)?))
                .await?;
            show(g, &v, None)
        }
        NodesCmd::AcceptHostname { node, yes } => {
            let s = resolve_node(&mut api, &node).await?;

            let (Some(id), Some(hostname), Some(reported)) =
                (s["id"].as_str(), s["hostname"].as_str(), s["reported_hostname"].as_str())
            else {
                return Err(CliError::usage(format!("{node} reports no other hostname; nothing to accept")));
            };

            confirm(g, yes, &format!("Use `{reported}` as the hostname of node {hostname} ({id})?"))?;
            let body = serde_json::to_value(AcceptHostnameRequest { hostname: reported.to_owned() })?;
            let v = api.call(reqwest::Method::PUT, &format!("/api/v1/servers/{id}/hostname"), Some(&body)).await?;
            show(g, &v, None)
        }
        NodesCmd::DnsName { node, label } => {
            let id = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let v = api
                .call(reqwest::Method::PUT, &format!("/api/v1/servers/{id}/dns-name"), Some(&dns_name_body(label)?))
                .await?;
            show(g, &v, None)
        }
        NodesCmd::Drain { node, yes } => {
            let s = resolve_node(&mut api, &node).await?;
            let id = s["id"].as_str().unwrap_or_default().to_owned();
            let hostname = s["hostname"].as_str().unwrap_or_default();
            let question = format!(
                "Drain node {hostname} ({id})? New placements skip it, and its services without local data move to \
                 other nodes."
            );
            confirm(g, yes, &question)?;

            let v = api.post(&format!("/api/v1/servers/{id}/drain"), &json!({})).await?;
            show(g, &v, None)
        }
        NodesCmd::Undrain { node } => {
            let id = resolve_node(&mut api, &node).await?["id"].as_str().unwrap_or_default().to_owned();
            let v = api.post(&format!("/api/v1/servers/{id}/undrain"), &json!({})).await?;
            show(g, &v, None)
        }
        NodesCmd::Files(_) | NodesCmd::Extra(_) => Ok(()),
        NodesCmd::Revoke { node, code, yes } | NodesCmd::Remove { node, code, yes } => {
            let s = resolve_node(&mut api, &node).await?;
            let id = s["id"].as_str().unwrap_or_default().to_owned();
            let hostname = s["hostname"].as_str().unwrap_or_default().to_owned();

            let question = if remove {
                format!(
                    "Remove node {hostname} ({id}) from {}? Its certificate is revoked and the node, its \
                     services, stack parts, file settings, tunnels, metrics history and alarms are deleted. \
                     This cannot be undone.",
                    t.server
                )
            } else {
                format!("Revoke node {hostname} ({id}) on {}? It will disconnect and must be re-enrolled.", t.server)
            };

            confirm_delete(g, &DeletePrompt { what: &question, expected: &hostname, yes })?;

            // The server wants the host name typed as confirmation and, when it
            // requires MFA and you have enrolled, a fresh one-time code (a
            // missing code counts as a failed attempt, so ask first).
            let code = match code {
                Some(c) => Some(c),
                None => {
                    let me = api.get("/api/v1/me").await?;
                    let caps = api.get("/api/capabilities").await.unwrap_or(Value::Null);
                    let required = caps["capabilities"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .any(|c| c["id"] == "security.mfa_required" && c["enabled"] == true);

                    if required && me["mfa_enrolled"] == true {
                        Some(crate::api::prompt_code(g.non_interactive)?)
                    } else {
                        None
                    }
                }
            };

            let body = revoke_body(hostname.clone(), code)?;

            if remove {
                api.call(reqwest::Method::DELETE, &format!("/api/v1/servers/{id}"), Some(&body)).await?;
                return show(g, &json!({ "removed": id, "hostname": hostname }), None);
            }

            let v = api.post(&format!("/api/v1/servers/{id}/revoke"), &body).await?;
            show(g, &v, None)
        }
    }
}

/// The body of `PUT /api/v1/tags/server/{id}`.
pub(super) fn tags_body(tags: Vec<String>) -> Result<Value> {
    Ok(serde_json::to_value(SetTags { tags })?)
}

/// What to say about a node whose machine reports another hostname.
pub(super) fn renamed_note(node: &Value) -> Option<String> {
    let (hostname, reported) = (node["hostname"].as_str()?, node["reported_hostname"].as_str()?);

    Some(format!(
        "note: {hostname} now reports the hostname {reported}; accept it with `forge nodes accept-hostname {hostname}`"
    ))
}

/// The body of `PUT /api/v1/servers/{id}/name`.
pub(super) fn rename_body(name: String) -> Result<Value> {
    Ok(serde_json::to_value(RenameRequest { name })?)
}

/// The body of `PUT /api/v1/servers/{id}/dns-name`.
pub(super) fn dns_name_body(label: String) -> Result<Value> {
    Ok(serde_json::to_value(DnsNameRequest { label })?)
}

/// The body of `POST /api/v1/servers/{id}/revoke` and `DELETE
/// /api/v1/servers/{id}`: the typed host name and the one-time code.
pub(super) fn revoke_body(confirm_hostname: String, totp_code: Option<String>) -> Result<Value> {
    Ok(serde_json::to_value(RevokeRequest { confirm_hostname, totp_code })?)
}

/// Keeps the nodes in cluster `id`.
pub(crate) fn filter_cluster(rows: &mut Vec<Value>, id: &str) {
    rows.retain(|s| s["cluster_id"].as_str() == Some(id));
}

/// A node command's output for people: plain text stays text; `ping` and
/// `service_status` answers are objects shown as key/value.
pub(crate) fn command_result(kind: &str, output: &Value) -> Value {
    match output {
        Value::Null => json!(format!("{kind}: done (no output)")),
        Value::String(s) => match serde_json::from_str::<Value>(s) {
            Ok(v @ (Value::Object(_) | Value::Array(_))) => v,
            _ => json!(s.trim_end()),
        },
        other => other.clone(),
    }
}
