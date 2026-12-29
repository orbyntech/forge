//! Compose container states pushed by agents between deploys (D-172): each
//! stack node's stored rows follow the node's containers, and names follow
//! the rows. So do the services registered from the stack (D-352): alerts,
//! the service list and the service page read their state.

use std::collections::{BTreeMap, HashMap};

use forge_core::model::{Service, ServiceRuntime};
use forge_core::ports::{InstanceObservation, ServiceRepository, TenancyRepository};
use forge_core::service_copies::{ServiceCopies, ServiceCopy};
use forge_core::stacks::{Stack, StackRepository};
use forge_core::{Clock, DomainResult, ServerId};
use serde_json::{Value, json};

/// What recording a push reads and writes.
#[derive(Debug, Clone, Copy)]
pub struct StatePorts<'a> {
    pub stacks: &'a dyn StackRepository,
    pub tenancy: &'a dyn TenancyRepository,
    pub services: &'a dyn ServiceRepository,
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

/// What one push said.
#[derive(Debug, Default)]
pub struct Pushed {
    /// A stored row changed: the caller pokes the names.
    pub changed: bool,
    /// The containers of every compose service on the node.
    pub services: Vec<ServiceCopies>,
}

/// Applies one node's push. Stacks are matched by their label
/// (`<environment slug>/<stack>`); unknown labels are ignored. Errors are
/// logged: a heartbeat never fails on it.
pub async fn ingest(ports: StatePorts<'_>, server: ServerId, states_json: &str) -> Pushed {
    let pushed: BTreeMap<String, Vec<Value>> = match serde_json::from_str(states_json) {
        Ok(p) => p,
        Err(e) => {
            tracing::debug!(%server, error = %e, "malformed stack states");

            return Pushed::default();
        }
    };

    match apply(ports, server, &pushed).await {
        Ok(seen) => seen,
        Err(e) => {
            tracing::warn!(%server, error = %e, "recording stack states failed");

            Pushed::default()
        }
    }
}

async fn apply(ports: StatePorts<'_>, server: ServerId, pushed: &BTreeMap<String, Vec<Value>>) -> DomainResult<Pushed> {
    let mut seen = Pushed::default();
    let mut services = ports.services.list_server_services(server).await?;
    services.retain(|s| s.runtime == ServiceRuntime::ComposeService);

    for mut node in ports.stacks.nodes_on_server(server).await? {
        let Some(stack) = ports.stacks.get_stack(node.stack_id).await? else { continue };
        let env = ports.tenancy.get_environment(stack.environment_id).await?;
        let label = format!("{}/{}", crate::stacks::ns_slug(&env.name), stack.name);
        let rows = pushed.get(&label).map_or(&[][..], Vec::as_slice);
        let id = stack.id.to_string();
        let mine: Vec<&Service> = services.iter().filter(|s| s.spec["stack_id"].as_str() == Some(&id)).collect();
        seen.services.extend(copies(ports.stacks, &stack, &mine, rows).await?);
        let merged = merge_rows(&node.state, rows);

        if merged == node.state {
            continue;
        }

        node.state = merged;
        node.updated_at = ports.clock.now();
        ports.stacks.put_node(&node).await?;
        seen.changed = true;
    }

    record(ports.services, ports.clock, server, &seen.services).await?;

    Ok(seen)
}

/// Records what the containers say as the state of each service's instance.
pub async fn record(
    services: &dyn ServiceRepository,
    clock: &dyn Clock,
    server: ServerId,
    seen: &[ServiceCopies],
) -> DomainResult<()> {
    let at = clock.now();
    let states: Vec<_> = seen
        .iter()
        .map(|s| {
            let (state, exit_code) = s.state();
            (s.service, InstanceObservation { state: Some(state), exit_code, at })
        })
        .collect();

    services.observe_instances(server, &states).await
}

/// The containers of each of `services` in `rows`, the stack's containers on
/// one node. A service without any is gone, and says so.
pub async fn copies(
    stacks: &dyn StackRepository,
    stack: &Stack,
    services: &[&Service],
    rows: &[Value],
) -> DomainResult<Vec<ServiceCopies>> {
    let mut out: Vec<(String, ServiceCopies)> = services
        .iter()
        .filter_map(|s| {
            let name = s.spec["service"].as_str()?.to_owned();
            let copies = rows.iter().filter(|r| r["service"] == name.as_str()).filter_map(copy).collect();

            Some((name, ServiceCopies { service: s.id, copies, one_off: false }))
        })
        .collect();

    // Only a service that ended without an error can be a finished task, so
    // the compose file is read only then.
    if out.iter().any(|(_, s)| s.state().0 == "exited" && s.state().1.unwrap_or(0) == 0)
        && let Some(revision) = stacks.get_revision(stack.id, stack.deployed_revision).await?
        && let Ok(tree) = crate::stacks::parse_compose(&revision.content)
    {
        for (name, seen) in &mut out {
            seen.one_off = is_one_off(&tree, name);
        }
    }

    Ok(out.into_iter().map(|(_, s)| s).collect())
}

fn copy(row: &Value) -> Option<ServiceCopy> {
    // An older agent's rows, and those of a deploy, lack some fields or
    // carry `null`; such a row still has a name and a state.
    let text = |k: &str| row[k].as_str().map_or_else(String::new, str::to_owned);

    row["state"].as_str().map(|state| ServiceCopy {
        name: text("name"),
        container_id: text("container_id"),
        state: state.to_owned(),
        // `docker compose ps` gives a running container exit code 0.
        exit_code: row["exit_code"].as_i64().filter(|_| state != "running"),
        health: text("health"),
    })
}

/// Whether the compose service `name` is a task that ends: Compose is told
/// not to start it again after a clean end, or another service waits for it
/// to complete.
fn is_one_off(tree: &Value, name: &str) -> bool {
    let restart = tree["services"][name]["restart"].as_str();

    if restart.is_some_and(|r| r == "no" || r.starts_with("on-failure")) {
        return true;
    }

    tree["services"]
        .as_object()
        .into_iter()
        .flatten()
        .any(|(_, s)| s["depends_on"][name]["condition"].as_str() == Some("service_completed_successfully"))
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

    #[test]
    fn a_task_is_told_from_a_service_that_ended() {
        let tree = crate::stacks::parse_compose(
            "services:\n  web:\n    image: a\n    depends_on:\n      migrate: { condition: service_completed_successfully }\n      db: { condition: service_started }\n  migrate: { image: a }\n  db: { image: b }\n  seed: { image: c, restart: \"no\" }\n",
        )
        .unwrap();
        let tasks: Vec<&str> = ["web", "migrate", "db", "seed"].into_iter().filter(|s| is_one_off(&tree, s)).collect();
        assert_eq!(tasks, ["migrate", "seed"]);
    }
}
