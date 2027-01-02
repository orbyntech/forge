//! Which container is this service's own. A container name alone does not
//! say: environment `a-b` with service `c` and environment `a` with service
//! `b-c` share one, and anyone may name a container by hand (D-296).

use std::path::Path;
use std::time::Duration;

use forge_catalog::AppSpec;
use serde_json::Value;

use super::error::{AppsError, AppsResult};
use crate::docker;

/// The label Forge puts on every container it deploys, next to `forge.app`.
/// People may set `forge.app` themselves to attribute logs, so it is no
/// proof on its own.
const SLOT_LABEL: &str = "/Config/Labels/forge.slot";

/// Whether Docker's inspect answer is the container Forge deployed for
/// `spec`, in its slot.
fn is_own(inspect: &Value, spec: &AppSpec) -> bool {
    let label = format!("{}/{}", spec.environment, spec.name);

    docker::is_app_container(inspect, &label)
        && inspect.pointer(SLOT_LABEL).and_then(Value::as_str) == Some(spec.slot.as_str())
}

/// Who a container that is not the service's own belongs to, for people.
fn owner(inspect: &Value) -> String {
    let app = inspect.pointer("/Config/Labels/forge.app").and_then(Value::as_str);

    match app.filter(|_| inspect.pointer(SLOT_LABEL).is_some()) {
        Some(app) => format!("the Forge service {app}"),
        None => "a container Forge did not deploy".into(),
    }
}

/// The id of the container Forge deployed for `spec`; `None` when nothing
/// has its name. Someone else's container under that name is an error.
pub(crate) async fn deployed_container(socket: &Path, spec: &AppSpec, t: Duration) -> AppsResult<Option<String>> {
    let name = spec.unit();
    let path = format!("/containers/{name}/json");

    let Some(found) = docker::api_with_registry_auth(socket, "GET", &path, None, t).await? else {
        return Ok(None);
    };

    if !is_own(&found, spec) {
        return Err(AppsError::ContainerNameTaken { name, owner: owner(&found) });
    }

    let id = found["Id"].as_str().filter(|id| !id.is_empty()).ok_or_else(|| docker::unreported("container id"))?;

    Ok(Some(id.to_owned()))
}

/// The container that runs `spec` now, to act on: the adopted one until the
/// first deploy (D-180), which carries no Forge label, otherwise
/// [`deployed_container`].
pub(crate) async fn current_container(socket: &Path, spec: &AppSpec, t: Duration) -> AppsResult<Option<String>> {
    if spec.adopted_container.is_empty() {
        deployed_container(socket, spec, t).await
    } else {
        Ok(Some(spec.adopted_container.clone()))
    }
}

/// How long Docker may take to stop container `id`: its own stop timeout,
/// which the settings now may no longer say, on top of `t`. Without an
/// answer it is `t`, which covers Docker's default of 10 seconds.
async fn stop_limit(socket: &Path, id: &str, t: Duration) -> Duration {
    let path = format!("/containers/{id}/json");

    match docker::api_with_registry_auth(socket, "GET", &path, None, t).await {
        Ok(Some(inspect)) => t + docker::stop_grace(&inspect),
        _ => t,
    }
}

/// Starts, stops or restarts (`verb`) container `id`, giving it the stop
/// timeout it was created with. `None`: there is no such container.
pub(crate) async fn change_state(socket: &Path, id: &str, verb: &str, t: Duration) -> AppsResult<Option<()>> {
    let limit = if verb == "start" { t } else { stop_limit(socket, id, t).await };
    let path = format!("/containers/{id}/{verb}");

    Ok(docker::api_with_registry_auth(socket, "POST", &path, None, limit).await?.map(|_| ()))
}

/// Removes the container Forge deployed for `spec` so a new one can take its
/// name. Someone else's container is left alone and is an error.
pub(crate) async fn make_way(socket: &Path, spec: &AppSpec, t: Duration) -> AppsResult<()> {
    if let Some(id) = deployed_container(socket, spec, t).await? {
        stop_and_remove(socket, &id, t).await?;
    }

    Ok(())
}

/// Removes the container that runs `spec` now. Someone else's container
/// under its name is left alone: this service then has none to remove, and
/// it must stay possible to take the service off the node.
pub(crate) async fn remove_current(socket: &Path, spec: &AppSpec, t: Duration) -> AppsResult<()> {
    match current_container(socket, spec, t).await {
        Ok(Some(id)) => stop_and_remove(socket, &id, t).await,
        Ok(None) => Ok(()),
        Err(e @ AppsError::ContainerNameTaken { .. }) => {
            tracing::warn!(app = %spec.key(), error = %e, "nothing removed");

            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Stops container `id`, so the app can finish its work, then removes it.
/// Docker kills it only after its stop timeout. Not running, or gone already,
/// is fine. A failed stop does not keep the container: the removal is forced.
async fn stop_and_remove(socket: &Path, id: &str, t: Duration) -> AppsResult<()> {
    if let Err(error) = change_state(socket, id, "stop", t).await {
        tracing::warn!(container = id, %error, "could not stop the container, removing it anyway");
    }

    docker::api_with_registry_auth(socket, "DELETE", &format!("/containers/{id}?force=1"), None, t).await?;

    Ok(())
}
