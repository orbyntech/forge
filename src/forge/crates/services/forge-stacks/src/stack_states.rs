//! Compose container states pushed by agents between deploys
//! (D-172): each stack node's stored rows follow the
//! node's containers, and names follow the rows.

use std::collections::{BTreeMap, HashMap};

use forge_core::ports::TenancyRepository;
use forge_core::stacks::StackRepository;
use forge_core::{Clock, ServerId};
use serde_json::{Value, json};

/// What recording a push reads and writes.
#[derive(Debug, Clone, Copy)]
pub struct StatePorts<'a> {
    pub stacks: &'a dyn StackRepository,
    pub tenancy: &'a dyn TenancyRepository,
    pub clock: &'a dyn Clock,
}

/// Fields a push owns in a row; the rest (ports, image) comes from the
/// last deploy and stays.
const PUSHED: &[&str] = &["service", "state", "health", "number", "mesh_ip"];

/// Fields the last `compose ps` read that describe the state it saw
/// (Docker's `status` text, the start time). A push that changes the state
/// drops them rather than keep "Up 2 seconds" on an exited container.
const READ_WITH_STATE: &[&str] = &["status", "started_at"];

/// The stored rows updated with pushed ones, matched by container name.
/// Containers the push no longer lists are gone and dropped; new ones are
/// added. A row whose state changes loses its [`READ_WITH_STATE`] fields.
#[must_use]
pub fn merge_rows(stored: &Value, pushed: &[Value]) -> Value {
    let old: HashMap<&str, &Value> =
        stored.as_array().into_iter().flatten().filter_map(|r| Some((r["name"].as_str()?, r))).collect();
    let mut out = Vec::with_capacity(pushed.len());

    for p in pushed {
        let Some(name) = p["name"].as_str() else { continue };
        let mut row = old.get(name).map_or_else(|| json!({ "name": name }), |r| (*r).clone());

        if row.get("state") != p.get("state")
            && let Some(fields) = row.as_object_mut()
        {
            for k in READ_WITH_STATE {
                fields.remove(*k);
            }
        }

        for k in PUSHED {
            row[*k] = p.get(*k).cloned().unwrap_or(Value::Null);
        }

        out.push(row);
    }

    Value::Array(out)
}

/// Applies one node's push. Stacks are matched by their label
/// (`<environment slug>/<stack>`); unknown labels are ignored. Returns
/// whether any row changed (the caller then pokes the names). Errors are
/// logged: a heartbeat never fails on it.
pub async fn ingest(ports: StatePorts<'_>, server: ServerId, states_json: &str) -> bool {
    let pushed: BTreeMap<String, Vec<Value>> = match serde_json::from_str(states_json) {
        Ok(p) => p,
        Err(e) => {
            tracing::debug!(%server, error = %e, "malformed stack states");

            return false;
        }
    };

    match apply(ports, server, &pushed).await {
        Ok(changed) => changed,
        Err(e) => {
            tracing::warn!(%server, error = %e, "recording stack states failed");

            false
        }
    }
}

async fn apply(
    ports: StatePorts<'_>,
    server: ServerId,
    pushed: &BTreeMap<String, Vec<Value>>,
) -> forge_core::DomainResult<bool> {
    let mut changed = false;

    for mut node in ports.stacks.nodes_on_server(server).await? {
        let Some(stack) = ports.stacks.get_stack(node.stack_id).await? else { continue };
        let env = ports.tenancy.get_environment(stack.environment_id).await?;
        let label = format!("{}/{}", crate::stacks::ns_slug(&env.name), stack.name);
        let rows = pushed.get(&label).map_or(&[][..], Vec::as_slice);
        let merged = merge_rows(&node.state, rows);

        if merged == node.state {
            continue;
        }

        node.state = merged;
        node.updated_at = ports.clock.now();
        ports.stacks.put_node(&node).await?;
        changed = true;
    }

    Ok(changed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pushed_rows_replace_state_and_keep_deploy_fields() {
        let stored = json!([
            { "name": "p-api-1", "service": "api", "state": "running", "ports": [8080], "image": "api:1" },
            { "name": "p-api-2", "service": "api", "state": "running" },
        ]);
        let pushed = vec![
            json!({ "name": "p-api-1", "service": "api", "state": "running", "health": "healthy", "number": 1, "mesh_ip": "10.64.12.4" }),
            json!({ "name": "p-api-3", "service": "api", "state": "running", "number": 3 }),
        ];
        let m = merge_rows(&stored, &pushed);
        let rows = m.as_array().unwrap();

        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["image"], "api:1");
        assert_eq!(rows[0]["mesh_ip"], "10.64.12.4");
        assert_eq!(rows[1]["name"], "p-api-3");
        assert!(rows.iter().all(|r| r["name"] != "p-api-2"));
    }

    #[test]
    fn a_state_change_drops_the_status_read_with_the_old_state() {
        let stored = json!([
            { "name": "p-api-1", "state": "running", "status": "Up 2 seconds", "started_at": 1_000 },
            { "name": "p-db-1", "state": "running", "status": "Up 2 seconds", "started_at": 2_000 },
        ]);
        let pushed = vec![
            json!({ "name": "p-api-1", "service": "api", "state": "exited" }),
            json!({ "name": "p-db-1", "service": "db", "state": "running" }),
        ];
        let m = merge_rows(&stored, &pushed);

        assert_eq!(m[0]["state"], "exited");
        assert!(m[0].get("status").is_none() && m[0].get("started_at").is_none(), "{m}");
        assert_eq!(m[1]["started_at"], 2_000);
    }
}
