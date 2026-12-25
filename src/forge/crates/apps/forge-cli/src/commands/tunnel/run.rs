//! Dispatching `forge tunnel` subcommands; `list` and `close`.

use serde_json::json;

use crate::error::{CliError, Result};
use crate::out;
use crate::{Global, connect, target};

use super::*;

pub async fn run(g: &Global, cmd: TunnelCmd) -> Result<()> {
    if let TunnelCmd::Ports { action } = cmd {
        return ports(g, action);
    }
    let t = target(g)?;
    let mut api = connect(g, &t).await?;

    match cmd {
        TunnelCmd::Open { target: ta, all, local_port, bind, allow_remote_bind, lifetime, direct, reason } => {
            let how = How { local_port, bind, allow_remote_bind, direct, reason };
            open(g, t, api, &ta, all, how, &lifetime).await
        }
        TunnelCmd::List { all } => {
            let mut v = api.get(&format!("/api/v1/tunnels{}", if all { "?all=true" } else { "" })).await?;
            let nodes = api.get("/api/v1/servers").await.ok().and_then(|v| v.as_array().cloned()).unwrap_or_default();
            let mut rows = if v.is_array() { v } else { v["tunnels"].take() };

            for r in rows.as_array_mut().into_iter().flatten() {
                let id = s(r, "server_id").to_owned();
                let fallback = s(r, "server").to_owned();
                r["node"] = json!(name_of(&nodes, &id, &fallback));
                r["target_text"] = json!(target_text(&r["target"]));
                r["up"] = json!(size(r["bytes_up"].as_u64().unwrap_or(0)));
                r["down"] = json!(size(r["bytes_down"].as_u64().unwrap_or(0)));
                r["expires"] = json!(expiry_text(r).trim_start_matches("expires ").to_owned());
            }

            out::result(g.output, &rows, Some(COLS));
            Ok(())
        }
        TunnelCmd::Close { id, id_flag } => {
            let id = id.or(id_flag).ok_or_else(|| CliError::usage("which tunnel? pass its id"))?;
            api.call(reqwest::Method::DELETE, &format!("/api/v1/tunnels/{}", crate::support::lookup::enc(&id)), None)
                .await?;
            out::result(g.output, &json!({ "closed": id }), None);
            Ok(())
        }
        TunnelCmd::Grants(cmd) => grants(g, &mut api, cmd).await,
        TunnelCmd::Ports { .. } => Ok(()),
    }
}
