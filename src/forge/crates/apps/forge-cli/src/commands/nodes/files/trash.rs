//! `forge nodes files trash`: the node's file trash.

use clap::Subcommand;
use serde_json::json;

use crate::Global;
use crate::api::Api;
use crate::encode::enc;
use crate::error::Result;
use crate::out;
use crate::support::{DeletePrompt, confirm_delete};

use super::*;

#[derive(Subcommand, Debug)]
pub enum TrashCmd {
    /// Trashed entries.
    List {
        node: String,
        #[arg(long)]
        root: Option<String>,
    },
    /// Restore one entry by id.
    Restore {
        node: String,
        id: String,
        #[arg(long)]
        root: Option<String>,
        #[arg(long)]
        overwrite: bool,
    },
    /// Purge one entry, or the whole trash without --id.
    Purge {
        node: String,
        #[arg(long)]
        id: Option<String>,
        #[arg(long)]
        root: Option<String>,
        /// Accepted and ignored: a delete always asks for the name (`--yes` cannot skip it).
        #[arg(long, hide = true)]
        yes: bool,
    },
}

/// `forge nodes files trash …`: list, restore or purge trashed entries.
pub(super) async fn trash(g: &Global, mut api: Api, cmd: TrashCmd) -> Result<()> {
    match cmd {
        TrashCmd::List { node, root } => {
            let id = node_id(&mut api, &node).await?;
            let q = root.map(|r| format!("?root={}", enc(&r))).unwrap_or_default();
            let v = api.get(&format!("{}/trash{q}", base(&id))).await?;
            let entries = v.get("entries").cloned().unwrap_or(v);
            out::result(
                g.output,
                &entries,
                Some(&[("ID", "/id"), ("PATH", "/path"), ("KIND", "/kind"), ("SIZE", "/size")]),
            );
        }
        TrashCmd::Restore { node, id: entry, root, overwrite } => {
            let id = node_id(&mut api, &node).await?;
            let v = api
                .post(&format!("{}/trash/restore", base(&id)), &restore_body(root.as_deref(), &entry, overwrite)?)
                .await?;
            out::result(g.output, &v, None);
        }
        TrashCmd::Purge { node, id: entry, root, yes } => {
            let id = node_id(&mut api, &node).await?;
            let what = entry.as_deref().map_or_else(|| "the whole trash".to_owned(), |e| format!("trash entry {e}"));
            confirm_delete(
                g,
                &DeletePrompt {
                    what: &format!("Permanently purge {what} on {node}?"),
                    expected: entry.as_deref().unwrap_or(&node),
                    yes,
                },
            )?;
            let v = api.post(&format!("{}/trash/purge", base(&id)), &json!({ "root": root, "id": entry })).await?;
            out::result(g.output, &v, None);
        }
    }

    Ok(())
}
