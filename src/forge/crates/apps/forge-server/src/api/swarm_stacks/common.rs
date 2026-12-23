//! Shared pieces of the Swarm handlers: audit names, the caller's principal,
//! loading a stack in a swarm, and the routes.

use forge_core::ClusterId;
use forge_core::StackId;
use forge_core::stacks::Stack;

use super::{
    addresses, convert, convert_check, ensure_shared, networks, objects, prune_objects, put_object, remove_object,
    stack_deploy, stack_get, stack_remove, stack_service, stack_service_logs, stacks, task_stats,
};
use crate::api::areas::StacksArea;
use crate::auth::Caller;
use crate::error::ApiResult;
use crate::state::AppState;

pub const AUDIT_STACK: &str = "swarm.stack";
pub const AUDIT_STACK_SERVICE: &str = "swarm.stack.service";
pub const AUDIT_OBJECT_PUT: &str = "swarm.object.put";
pub const AUDIT_OBJECT_REMOVE: &str = "swarm.object.remove";
pub const AUDIT_OBJECT_PRUNE: &str = "swarm.object.prune";
pub const AUDIT_NETWORK_SHARED: &str = "swarm.network.shared";
pub const AUDIT_CONVERT: &str = "cluster.convert";

pub(super) fn principal(caller: &Caller) -> String {
    caller.principal().to_string()
}

pub(super) async fn swarm_stack(state: &StacksArea, id: StackId) -> ApiResult<(Stack, ClusterId)> {
    let stack = crate::api::stacks::load(state, id).await?;
    let cluster = state.swarm_stacks.cluster_of(&stack).await?;

    Ok((stack, cluster))
}

pub fn routes() -> axum::Router<AppState> {
    use axum::routing::{delete, get, post};

    axum::Router::new()
        .route("/clusters/{id}/swarm/stacks", get(stacks))
        .route("/clusters/{id}/swarm/networks", get(networks))
        .route("/clusters/{id}/swarm/networks/shared", post(ensure_shared))
        .route("/clusters/{id}/swarm/objects", get(objects).post(put_object))
        .route("/clusters/{id}/swarm/objects/prune", post(prune_objects))
        .route("/clusters/{id}/swarm/objects/{kind}/{name}", delete(remove_object))
        .route("/clusters/{id}/swarm/addresses", get(addresses))
        .route("/clusters/{id}/swarm/task-stats", get(task_stats))
        .route("/clusters/{id}/convert", get(convert_check).post(convert))
        .route("/stacks/{id}/swarm", get(stack_get))
        .route("/stacks/{id}/swarm/deploy", post(stack_deploy))
        .route("/stacks/{id}/swarm/remove", post(stack_remove))
        .route("/stacks/{id}/swarm/services/{service}", post(stack_service))
        .route("/stacks/{id}/swarm/services/{service}/logs", get(stack_service_logs))
}
