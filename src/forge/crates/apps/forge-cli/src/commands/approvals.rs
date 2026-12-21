//! `forge approvals`.

use clap::Subcommand;
use serde_json::json;

use crate::error::{CliError, Exit, Result};
use crate::out::{self, Col};
use crate::support::confirm;
use crate::{Global, connect, target};

use crate::support::lookup::*;

pub(crate) const APPROVAL_COLS: &[Col] = &[
    ("ID", "/id"),
    ("STATUS", "/status"),
    ("KIND", "/kind"),
    ("ACTION", "/action"),
    ("SUMMARY", "/summary"),
    ("REQUESTER", "/requester"),
    ("EXPIRES", "/expires_at"),
];

#[derive(Subcommand, Debug)]
pub enum ApprovalsCmd {
    /// Changes your AI connectors asked for (`mcp.tool`) or ran directly in
    /// auto mode (`mcp.auto`).
    List {
        /// Only this status: pending, approved, denied, executed, failed, expired, cancelled, unknown.
        #[arg(long)]
        status: Option<String>,
        /// Everyone's requests (needs user.manage).
        #[arg(long)]
        all: bool,
        #[command(flatten)]
        paging: out::PageArgs,
    },
    /// One request, with the exact call it would make.
    Get { id: String },
    /// Refuse a pending request; nothing runs.
    Deny {
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Approving happens in the console only, so an agent that runs this CLI
    /// cannot approve its own request. Prints where to go.
    Approve { id: String },
}

pub async fn approvals(g: &Global, cmd: ApprovalsCmd) -> Result<()> {
    let t = target(g)?;
    if let ApprovalsCmd::Approve { id } = &cmd {
        return Err(CliError::new(
            Exit::MfaRequired,
            format!(
                "approve requests in the Forge console: {}/approvals?id={} (the CLI can list and deny only, so an agent cannot approve its own request)",
                t.server,
                enc(id)
            ),
        )
        .with_code("approval_in_console"));
    }
    let mut api = connect(g, &t).await?;

    match cmd {
        ApprovalsCmd::List { status, all, paging } => {
            let mut q = Vec::new();

            if let Some(s) = status {
                q.push(format!("status={}", enc(&s)));
            }

            if all {
                q.push("all=true".to_owned());
            }

            let path = if q.is_empty() {
                "/api/v1/approvals".to_owned()
            } else {
                format!("/api/v1/approvals?{}", q.join("&"))
            };

            let v = api.get(&path).await?;
            out::list_value(g.output, v, "/approvals", Some(APPROVAL_COLS), paging);
            Ok(())
        }
        ApprovalsCmd::Get { id } => {
            let v = api.get(&format!("/api/v1/approvals/{}", enc(&id))).await?;
            show(g, &v, None)
        }
        ApprovalsCmd::Deny { id, yes } => {
            let a = api.get(&format!("/api/v1/approvals/{}", enc(&id))).await?;
            confirm(g, yes, &format!("Deny request {id} ({})?", a["summary"].as_str().unwrap_or("?")))?;
            let v = api.post(&format!("/api/v1/approvals/{}/deny", enc(&id)), &json!({})).await?;
            show(g, &v, None)
        }
        ApprovalsCmd::Approve { .. } => Ok(()),
    }
}
