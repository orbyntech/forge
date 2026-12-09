//! Running a site's node commands as the caller, through the ingress area's
//! [`forge_ingress::sites::Sites`].

use std::time::Duration;

use forge_core::ServerId;
use forge_ingress::profiles::Actor;
use serde_json::Value;

use crate::api::areas::IngressArea;
use crate::auth::Caller;
use crate::error::ApiResult;
use forge_nodes::jobs::agent_command::NodeCommand;

use super::EndpointFlow;

/// The caller as the actor of the ingress use cases.
pub(crate) fn actor(caller: &Caller) -> Actor {
    Actor { principal: caller.principal(), context: caller.ctx() }
}

/// Runs one agent command as `caller` and waits up to `wait` for its
/// result, optionally marked as sent by the endpoint flow.
pub(crate) async fn run_for(
    state: &IngressArea,
    caller: &Caller,
    server: ServerId,
    command: NodeCommand,
    wait: Duration,
    endpoint: Option<EndpointFlow>,
) -> ApiResult<Value> {
    Ok(state.sites.run_node(&actor(caller), server, command.to_value()?, wait, endpoint).await?)
}
