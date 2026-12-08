//! Runs a `forge alerts silences` subcommand.

use serde_json::Value;

use super::bodies::{extend_body, silence_body};
use super::commands::SilencesCmd;
use super::views::{SILENCE_COLS, row_of, show_one};
use crate::Global;
use crate::admincmd::{enc, looks_like_id, node_id};
use crate::api::Api;
use crate::cmds::confirm;
use crate::error::Result;
use crate::out;

const SILENCES: &str = "/api/v1/silences";

/// The most silences the server returns for one request.
const SERVER_MAX: usize = 500;

pub async fn run(g: &Global, server: &str, api: &mut Api, cmd: SilencesCmd) -> Result<()> {
    match cmd {
        SilencesCmd::List { state, workspace, paging } => {
            let page: out::Page = paging.into();
            let fetch = page.fetch().unwrap_or(SERVER_MAX).min(SERVER_MAX);
            let mut q = format!("{SILENCES}?limit={fetch}");

            if let Some(s) = state {
                q.push_str(&format!("&state={}", s.as_str()));
            }

            if let Some(w) = workspace {
                q.push_str(&format!("&workspace={}", enc(&w)));
            }

            let raw = crate::cmds::rows_of(api.get(&q).await?);
            let total = if raw.len() >= fetch { out::Total::AtLeast } else { out::Total::Rows };

            let rows = if g.output.is_machine() {
                raw
            } else {
                raw.iter().map(|v| row_of(v).and_then(|r| Ok(serde_json::to_value(r)?))).collect::<Result<_>>()?
            };

            out::list(g.output, rows, Some(SILENCE_COLS), page, total);
            Ok(())
        }
        SilencesCmd::Show { id } => {
            let v = api.get(&format!("{SILENCES}/{}", enc(&id))).await?;
            show_one(g, &v)
        }
        SilencesCmd::Create { flags } => {
            // Checked before the server is asked for anything.
            silence_body(&flags, flags.scope.nodes.clone())?;
            let mut nodes = Vec::with_capacity(flags.scope.nodes.len());

            for n in &flags.scope.nodes {
                nodes.push(if looks_like_id(n) { n.clone() } else { node_id(api, n).await? });
            }

            let body = silence_body(&flags, nodes)?;
            let v = api.post(SILENCES, &serde_json::to_value(&body)?).await?;
            show_one(g, &v)
        }
        SilencesCmd::Extend { id, flags } => {
            let body = extend_body(&flags)?;
            let v = api.post(&format!("{SILENCES}/{}/extend", enc(&id)), &serde_json::to_value(&body)?).await?;
            show_one(g, &v)
        }
        SilencesCmd::End { id, yes } => {
            confirm(
                g,
                yes,
                &format!("End silence {id} on {server} now? Alarms it covers that still fire will notify."),
            )?;
            let v = api.post(&format!("{SILENCES}/{}/end", enc(&id)), &Value::Object(serde_json::Map::new())).await?;
            show_one(g, &v)
        }
    }
}
