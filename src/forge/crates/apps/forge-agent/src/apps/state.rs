//! Running an operation and reporting app states.

use forge_catalog::swarm::RegistryAuth;
use forge_catalog::{AppSpec, Runtime};
use serde_json::{Value, json};

use super::error::{AppsError, AppsResult};
use super::*;
use crate::error::AgentResult;

/// Runs one action for a validated spec. `registry_auth` is Docker's
/// `X-Registry-Auth` for a container deploy from a private registry.
pub async fn run(action: &str, spec: &AppSpec, tail: u32, registry_auth: Option<&RegistryAuth>) -> AgentResult<Value> {
    Ok(run_action(action, spec, tail, registry_auth).await?)
}

/// [`run`] with the feature's error.
async fn run_action(action: &str, spec: &AppSpec, tail: u32, auth: Option<&RegistryAuth>) -> AppsResult<Value> {
    spec.validate().map_err(AppsError::Rejected)?;

    // A spec saved before the server refused reserved host ports: say so
    // before anything is pulled or created. Other actions still run, so
    // such a service can be stopped and removed.
    if action == "deploy" {
        spec.check_reserved_ports()?;
    }

    match spec.runtime {
        Runtime::Container => container(action, spec, tail, auth).await,
        Runtime::Systemd => native(action, spec, tail).await,
    }
}

/// Every container on the node, for the service reconciler (D-177):
/// `{app, name, slot, release, state, exit_code, container_id, health}` rows sorted
/// by app and slot. `app` is the `forge.app` label, empty on a container
/// Forge did not create; those rows let the server follow an adopted
/// container (D-180) by `name`.
pub async fn app_states() -> AgentResult<Value> {
    let list = crate::apps::docker_ops::get("/containers/json?all=1").await?;

    Ok(group_app_states(&list))
}

/// The rows of [`app_states`] from a `GET /containers/json` answer.
#[must_use]
pub fn group_app_states(list: &Value) -> Value {
    let mut rows: Vec<Value> = Vec::new();

    for c in list.as_array().into_iter().flatten() {
        let labels = &c["Labels"];
        let app = labels["forge.app"].as_str().unwrap_or_default();
        let name = c["Names"].as_array().and_then(|n| n.first()).and_then(Value::as_str).unwrap_or_default();

        rows.push(json!({
            "app": app,
            "name": name.trim_start_matches('/'),
            "slot": labels["forge.slot"].as_str().unwrap_or_default(),
            "release": labels["forge.release"].as_str().unwrap_or_default(),
            "state": c["State"].as_str().unwrap_or_default(),
            "exit_code": exit_code(c["Status"].as_str().unwrap_or_default()),
            "container_id": c["Id"].as_str().unwrap_or_default(),
            "health": crate::docker::health_in(c["Status"].as_str()),
        }));
    }

    rows.sort_by(|a, b| (a["app"].as_str(), a["slot"].as_str()).cmp(&(b["app"].as_str(), b["slot"].as_str())));

    Value::Array(rows)
}

/// The exit code in a Docker status line such as `Exited (137) 2 minutes ago`.
pub(crate) fn exit_code(status: &str) -> Option<i64> {
    let rest = status.strip_prefix("Exited (")?;
    let end = rest.find(')')?;

    rest[..end].parse().ok()
}
