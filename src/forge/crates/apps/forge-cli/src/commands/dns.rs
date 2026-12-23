//! `forge dns`: cluster DNS records and suffixes.

use clap::Subcommand;
use forge_api_types::name::SuffixRequest;
use serde_json::{Value, json};

use crate::error::Result;
use crate::out::Col;
use crate::{Global, connect, target};

use crate::support::*;

#[derive(Subcommand, Debug)]
pub enum DnsCmd {
    /// Local names of nodes and services, with addresses and published ports.
    List {
        /// Only this workspace (id).
        #[arg(long)]
        workspace: Option<String>,
        /// Only `node` or `service` names.
        #[arg(long, value_parser = ["node", "service"])]
        kind: Option<String>,
        /// Only this compose stack's service and replica names (stack id).
        #[arg(long)]
        stack: Option<String>,
    },
    /// Show or change the suffix every local name ends in.
    #[command(subcommand)]
    Suffix(SuffixCmd),
}

#[derive(Subcommand, Debug)]
pub enum SuffixCmd {
    /// Show the suffix in use and where it comes from.
    Get,
    /// Set the suffix of every local name (`home.arpa`, `corp.internal`).
    /// Platform admins, MFA-verified session. Old names stop resolving.
    Set {
        /// Lowercase DNS labels separated by dots, at most 63 characters.
        suffix: String,
    },
    /// Clear the runtime setting and go back to the config file's suffix.
    /// Asks you to type the current suffix at the terminal first.
    Reset,
}

pub(crate) const SUFFIX_COLS: &[Col] =
    &[("SUFFIX", "/suffix"), ("SOURCE", "/source"), ("CONFIG", "/config_suffix"), ("DEFAULT", "/default_suffix")];

pub(crate) const DNS_COLS: &[Col] = &[
    ("NAME", "/name"),
    ("KIND", "/kind"),
    ("NODE", "/node"),
    ("ADDRESS", "/address"),
    ("MESH", "/mesh_address"),
    ("PORTS", "/ports_text"),
];

pub async fn dns(g: &Global, cmd: DnsCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        DnsCmd::List { workspace, kind, stack } => {
            let mut q = Vec::new();

            if let Some(w) = workspace {
                q.push(format!("workspace={}", urlencoding(&w)));
            }

            if let Some(s) = stack {
                q.push(format!("stack={}", urlencoding(&s)));
            }

            let path = if q.is_empty() { "/api/v1/names".to_owned() } else { format!("/api/v1/names?{}", q.join("&")) };

            let v = api.get(&path).await?;
            let mut rows: Vec<Value> = v["names"].as_array().cloned().unwrap_or_default();

            if let Some(k) = kind {
                rows.retain(|r| r["kind"] == k.as_str());
            }

            for r in &mut rows {
                let ports: Vec<String> = r["ports"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|p| format!("{}/{}->{}", p["port"], p["proto"].as_str().unwrap_or("tcp"), p["target"]))
                    .collect();
                r["ports_text"] = json!(ports.join(", "));
            }

            show(g, &Value::Array(rows), Some(DNS_COLS))
        }
        DnsCmd::Suffix(c) => {
            let v = match c {
                SuffixCmd::Get => api.get("/api/v1/names/suffix").await?,
                SuffixCmd::Set { suffix } => {
                    api.call(reqwest::Method::PUT, "/api/v1/names/suffix", Some(&suffix_body(suffix)?)).await?
                }
                SuffixCmd::Reset => {
                    let now = api.get("/api/v1/names/suffix").await?;
                    let current = now["suffix"].as_str().filter(|s| !s.is_empty()).unwrap_or("reset");
                    let config = now["config_suffix"].as_str().unwrap_or("the config file's suffix");
                    let what = format!(
                        "Reset the local name suffix from {current} to {config}? Names ending in {current} stop resolving."
                    );
                    confirm_delete(g, &DeletePrompt { what: &what, expected: current, yes: false })?;
                    api.call(reqwest::Method::PUT, "/api/v1/names/suffix", Some(&suffix_body(String::new())?)).await?
                }
            };

            show(g, &v, Some(SUFFIX_COLS))
        }
    }
}

/// The body of `PUT /api/v1/names/suffix`; empty clears the runtime setting.
pub(super) fn suffix_body(suffix: String) -> Result<Value> {
    Ok(serde_json::to_value(SuffixRequest { suffix })?)
}

pub(crate) fn urlencoding(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

#[cfg(test)]
mod tests;
