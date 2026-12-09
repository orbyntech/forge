//! `forge tunnel ports`: the remembered local ports.

use serde_json::{Value, json};

use crate::error::{CliError, Exit, Result};
use crate::out;
use crate::{Global, ctx, target};

use super::*;

/// `kind:target@node:remote` → `(kind, target, node, remote)`.
pub(super) fn split_key(key: &str) -> Option<(&str, &str, &str, &str)> {
    let (kind, rest) = key.split_once(':')?;
    let (target, node_port) = rest.rsplit_once('@')?;
    let (node, remote) = node_port.rsplit_once(':')?;

    Some((kind, target, node, remote))
}

pub(super) fn ports(g: &Global, action: Option<PortsCmd>) -> Result<()> {
    let t = target(g)?;

    let Some(name) = t.context.clone() else {
        return Err(CliError::usage("remembered ports belong to a context; select one (`forge contexts use`)"));
    };

    match action {
        None => {
            let cfg = ctx::Config::load()?;
            let map = cfg.get(&name).map(|c| c.tunnel_ports.clone()).unwrap_or_default();
            let rows: Vec<Value> = map
                .iter()
                .map(|(k, local)| {
                    let (kind, tgt, node, remote) = split_key(k).unwrap_or(("?", k, "?", "?"));
                    let target = if matches!(kind, "ssh" | "raw") { kind.to_owned() } else { format!("{kind} {tgt}") };
                    json!({ "key": k, "kind": kind, "target": target, "node": node, "remote": remote, "local": local })
                })
                .collect();
            out::result(g.output, &Value::Array(rows), Some(PORT_COLS));
            Ok(())
        }
        Some(PortsCmd::Forget { target: what }) => {
            let gone = ctx::Config::update(|cfg| {
                let Some(c) = cfg.contexts.get_mut(&name) else { return Ok(Vec::new()) };
                let keys: Vec<String> = c.tunnel_ports.keys().cloned().collect();
                let exact: Vec<String> = keys.iter().filter(|k| *k == &what).cloned().collect();
                let by_target: Vec<String> = keys
                    .iter()
                    .filter(|k| split_key(k).is_some_and(|(_, tgt, node, _)| tgt == what || node == what))
                    .cloned()
                    .collect();
                let loose: Vec<String> = keys.iter().filter(|k| k.contains(&what)).cloned().collect();
                let hit = [exact, by_target, loose].into_iter().find(|v| !v.is_empty()).unwrap_or_default();

                for k in &hit {
                    c.tunnel_ports.remove(k);
                }

                Ok(hit)
            })?;

            if gone.is_empty() {
                return Err(CliError::new(
                    Exit::NotFound,
                    format!("no remembered port matches `{what}` (see `forge tunnel ports`)"),
                ));
            }

            out::result(g.output, &json!({ "forgotten": gone }), None);
            Ok(())
        }
    }
}
