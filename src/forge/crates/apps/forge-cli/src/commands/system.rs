//! `forge system`: updates.

use clap::Subcommand;
use forge_api_types::system::ApplyRequest;
use serde_json::{Value, json};

use crate::error::{CliError, Exit, Result};
use crate::support::confirm;
use crate::{Global, connect, target};

use crate::support::lookup::*;

#[derive(Subcommand, Debug)]
pub enum SystemCmd {
    /// Server version and whether an update is available.
    Update,
    /// Ask the release feed for a newer server version now.
    Check,
    /// Releases you can upgrade to, newest first (the running one marked).
    Releases,
    /// Install a server update (backs up the database first). Upgrades only.
    #[command(disable_version_flag = true)]
    Apply {
        /// The version to install: any listed release newer than the
        /// running one (default: the latest).
        #[arg(long, alias = "to")]
        version: Option<String>,
        /// After the server restarts, update the agents to it in canary
        /// batches (`rollout`), or leave them (`none`).
        #[arg(long, value_parser = ["rollout", "none"], default_value = "rollout")]
        agents: String,
        /// Nodes per batch for the agent rollout (1-100).
        #[arg(long, default_value_t = 1)]
        batch: usize,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn system(g: &Global, cmd: SystemCmd) -> Result<()> {
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        SystemCmd::Update => show(g, &api.get("/api/v1/system/update").await?, None),
        SystemCmd::Check => show(g, &api.post("/api/v1/system/update/check", &json!({})).await?, None),
        SystemCmd::Releases => {
            let v = api.get("/api/v1/system/update/releases").await?;
            show(
                g,
                &v["releases"],
                Some(&[("VERSION", "/version"), ("PUBLISHED", "/published_at"), ("CURRENT", "/current")]),
            )
        }
        SystemCmd::Apply { version, agents, batch, yes } => {
            let version = match version {
                Some(v) => v,
                None => {
                    let r = api.get("/api/v1/system/update/releases").await?;
                    r["releases"]
                        .as_array()
                        .and_then(|l| l.first())
                        .filter(|x| x["current"].as_bool() != Some(true))
                        .and_then(|x| x["version"].as_str())
                        .map(str::to_owned)
                        .ok_or_else(|| {
                            CliError::new(Exit::Conflict, "no server update is available").with_code("up_to_date")
                        })?
                }
            };

            let then = if agents == "rollout" { ", then its agents follow" } else { "" };
            confirm(g, yes, &format!("Update the Forge server at {} to {version}{then}? It restarts.", t.server))?;
            show(g, &api.post("/api/v1/system/update/apply", &apply_body(version, agents, batch)?).await?, None)
        }
    }
}

/// The body of `POST /api/v1/system/update/apply`.
pub(super) fn apply_body(version: String, agents: String, batch: usize) -> Result<Value> {
    Ok(serde_json::to_value(ApplyRequest { version, agents: Some(agents), batch: Some(batch) })?)
}

#[cfg(test)]
mod tests;
