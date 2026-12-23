//! `forge nodes files sftp`: SFTP gateway details and access grants.

use clap::Subcommand;
use reqwest::Method;
use serde_json::{Value, json};

use crate::Global;
use crate::api::Api;
use crate::encode::enc;
use crate::error::{CliError, Result};
use crate::out::{self, Format};
use crate::support::{DeletePrompt, confirm, confirm_delete};

use super::*;

#[derive(Subcommand, Debug)]
pub enum SftpCmd {
    /// Gateway host, port and host key fingerprint.
    Info { node: String },
    /// Access grants: on one node, or across the fleet without a node.
    List {
        /// Node name or id; omit to list every node you may see.
        node: Option<String>,
        /// Only `active`, `expired` or `revoked` grants.
        #[arg(long)]
        status: Option<String>,
        /// Match the name, id, creator or node name.
        #[arg(long)]
        search: Option<String>,
    },
    /// One grant (no secrets).
    Get { node: String, grant: String },
    /// Change a grant; the password stays the same. Needs a recent MFA check.
    Update {
        node: String,
        grant: String,
        #[arg(long)]
        name: Option<String>,
        /// Replace the roots (repeat).
        #[arg(long = "root")]
        roots: Vec<String>,
        /// Allow create, upload and rename (`true` or `false`).
        #[arg(long)]
        write: Option<bool>,
        /// Allow delete and replace (`true` or `false`).
        #[arg(long)]
        delete: Option<bool>,
        /// New lifetime in minutes, counted from now.
        #[arg(long, conflicts_with = "never")]
        minutes: Option<u32>,
        /// Never expire (needs `[sftp] allow_never_expiry` and `file.admin`).
        #[arg(long)]
        never: bool,
        /// Replace the allowed client addresses (IP or CIDR, repeat).
        #[arg(long = "allow-ip", conflicts_with = "any_ip")]
        allowed_ips: Vec<String>,
        /// Allow any client address.
        #[arg(long)]
        any_ip: bool,
        #[arg(long)]
        max_sessions: Option<u32>,
        /// Per-session bandwidth cap in KiB/s.
        #[arg(long, conflicts_with = "no_bandwidth_limit")]
        bandwidth_kbps: Option<u32>,
        #[arg(long)]
        no_bandwidth_limit: bool,
        /// Total bytes the grant may transfer.
        #[arg(long, conflicts_with = "no_transfer_limit")]
        transfer_limit: Option<u64>,
        #[arg(long)]
        no_transfer_limit: bool,
    },
    /// Replace a grant's password; prints the new one once. Open sessions close.
    ResetPassword {
        node: String,
        grant: String,
        #[arg(long)]
        yes: bool,
    },
    /// Issue temporary access; prints the password once.
    Grant {
        node: String,
        /// A label for the person or tool.
        #[arg(long)]
        name: String,
        /// Roots to expose (repeat); default: the whole node.
        #[arg(long = "root")]
        roots: Vec<String>,
        #[arg(long)]
        write: bool,
        #[arg(long)]
        delete: bool,
        /// Lifetime in minutes.
        #[arg(long, default_value_t = 60)]
        minutes: u32,
        /// Never expire (needs `[sftp] allow_never_expiry` and `file.admin`).
        #[arg(long)]
        never: bool,
        /// Allowed client addresses (IP or CIDR, repeat).
        #[arg(long = "allow-ip")]
        allowed_ips: Vec<String>,
        #[arg(long, default_value_t = 1)]
        max_sessions: u32,
    },
    /// Revoke a grant; open sessions close.
    Revoke {
        node: String,
        grant: String,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

/// Prints SFTP connection details with the one-time password.
fn print_connection(output: Format, v: &Value) {
    crate::history::capture::sensitive();

    if output == Format::Table {
        let c = &v["connection"];
        crate::outln!("host        {}", c["host"].as_str().unwrap_or_default());
        crate::outln!("port        {}", c["port"]);
        crate::outln!("username    {}", c["username"].as_str().unwrap_or_default());
        crate::outln!("password    {}", c["password"].as_str().unwrap_or_default());
        crate::outln!("fingerprint {}", c["fingerprint"].as_str().unwrap_or_default());
        crate::errln!("(the password is shown only once)");
    } else {
        out::result(output, v, None);
    }
}

/// `forge nodes files sftp …`: the node's SFTP gateway and its access grants.
pub(super) async fn sftp(g: &Global, mut api: Api, cmd: SftpCmd) -> Result<()> {
    match cmd {
        SftpCmd::Info { node } => {
            let id = node_id(&mut api, &node).await?;
            let v = api.get(&format!("{}/sftp", base(&id))).await?;
            out::result(g.output, &v, None);
        }
        SftpCmd::List { node, status, search } => {
            let mut q = Vec::new();

            if let Some(s) = &status {
                q.push(format!("status={}", enc(s)));
            }

            if let Some(s) = &search {
                q.push(format!("q={}", enc(s)));
            }

            if let Some(node) = node {
                let id = node_id(&mut api, &node).await?;
                q.insert(0, format!("server={}", enc(&id)));
            }

            let q = if q.is_empty() { String::new() } else { format!("?{}", q.join("&")) };
            let v = api.get(&format!("/api/v1/files/grants{q}")).await?;
            out::result(
                g.output,
                &v["grants"],
                Some(&[
                    ("ID", "/id"),
                    ("NAME", "/name"),
                    ("NODE", "/server_name"),
                    ("STATUS", "/status"),
                    ("WRITE", "/write"),
                    ("DELETE", "/delete"),
                    ("NEVER", "/never_expires"),
                    ("ROOTS", "/roots"),
                ]),
            );
        }
        SftpCmd::Get { node, grant } => {
            let id = node_id(&mut api, &node).await?;
            let v = api.get(&format!("{}/grants/{}", base(&id), enc(&grant))).await?;
            out::result(g.output, &v, None);
        }
        SftpCmd::Update {
            node,
            grant,
            name,
            roots,
            write,
            delete,
            minutes,
            never,
            allowed_ips,
            any_ip,
            max_sessions,
            bandwidth_kbps,
            no_bandwidth_limit,
            transfer_limit,
            no_transfer_limit,
        } => {
            let mut body = serde_json::Map::new();

            if let Some(v) = name {
                body.insert("name".into(), json!(v));
            }

            if !roots.is_empty() {
                body.insert("roots".into(), json!(roots));
            }

            if let Some(v) = write {
                body.insert("write".into(), json!(v));
            }

            if let Some(v) = delete {
                body.insert("delete".into(), json!(v));
            }

            if never {
                body.insert("never_expires".into(), json!(true));
            } else if let Some(m) = minutes {
                body.insert("expires_in_minutes".into(), json!(m));
                body.insert("never_expires".into(), json!(false));
            }

            if any_ip {
                body.insert("allowed_ips".into(), json!([]));
            } else if !allowed_ips.is_empty() {
                body.insert("allowed_ips".into(), json!(allowed_ips));
            }

            if let Some(v) = max_sessions {
                body.insert("max_sessions".into(), json!(v));
            }

            if no_bandwidth_limit {
                body.insert("bandwidth_kbps".into(), Value::Null);
            } else if let Some(v) = bandwidth_kbps {
                body.insert("bandwidth_kbps".into(), json!(v));
            }

            if no_transfer_limit {
                body.insert("transfer_limit".into(), Value::Null);
            } else if let Some(v) = transfer_limit {
                body.insert("transfer_limit".into(), json!(v));
            }

            if body.is_empty() {
                return Err(CliError::usage("nothing to change; pass at least one option"));
            }

            let id = node_id(&mut api, &node).await?;
            let v = api
                .call(Method::PATCH, &format!("{}/grants/{}", base(&id), enc(&grant)), Some(&Value::Object(body)))
                .await?;
            out::result(g.output, &v, None);
        }
        SftpCmd::ResetPassword { node, grant, yes } => {
            let id = node_id(&mut api, &node).await?;
            confirm(g, yes, &format!("Reset the password of SFTP access {grant} on {node}? Open sessions close."))?;
            let v = api.post(&format!("{}/grants/{}/reset-password", base(&id), enc(&grant)), &json!({})).await?;
            print_connection(g.output, &v);
        }
        SftpCmd::Grant { node, name, roots, write, delete, minutes, never, allowed_ips, max_sessions } => {
            let id = node_id(&mut api, &node).await?;
            let roots = if roots.is_empty() { vec!["node".to_owned()] } else { roots };
            let v = api
                .post(
                    &format!("{}/grants", base(&id)),
                    &json!({
                        "name": name, "roots": roots, "write": write, "delete": delete,
                        "expires_in_minutes": minutes, "never_expires": never, "allowed_ips": allowed_ips,
                        "max_sessions": max_sessions,
                    }),
                )
                .await?;
            print_connection(g.output, &v);
        }
        SftpCmd::Revoke { node, grant, yes } => {
            let id = node_id(&mut api, &node).await?;
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Revoke SFTP access {grant} on {node}? Open sessions close."),
                    expected: &grant,
                    yes,
                },
            )?;
            let v = api.post(&format!("{}/grants/{}/revoke", base(&id), enc(&grant)), &json!({})).await?;
            out::result(g.output, &v, None);
        }
    }

    Ok(())
}
